//! Image d'une fiche : PNG ou JPEG, vérifié et débarrassé de ses métadonnées.
//!
//! La structure du fichier est contrôlée, pas ses pixels : un écran doit encore
//! prévoir qu'une image ne se décode pas.
use std::fmt;

/// Une image tient, encodée, dans un enregistrement de 1 Mio.
pub const MAX_IMAGE_BYTES: usize = 700 * 1024;
/// Côté le plus long, en pixels.
pub const MAX_SIDE: u32 = 4096;
/// Vignette « IMAGE ABSENTE », en noir et blanc, qui remplace une image qu'une
/// archive n'emporte pas (#42). La changer ferait passer pour de vraies images les
/// vignettes déjà écrites.
const ABSENT: &[u8] = include_bytes!("absent.png");

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// Morceaux d'un PNG utiles à l'affichage. Les textes, dates et EXIF partent.
const PNG_KEPT: &[&[u8]] = &[
    b"IHDR", b"PLTE", b"IDAT", b"IEND", b"tRNS", b"gAMA", b"cHRM", b"sRGB", b"iCCP", b"sBIT",
    b"pHYs",
];

#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    bytes: Vec<u8>,
    png: bool,
}

/// Le contenu d'une image ne va dans aucun message.
impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Picture({}, {} octets)", self.mime(), self.bytes.len())
    }
}

impl Picture {
    /// `None` pour tout autre format, un fichier mal formé ou trop grand. Le lieu,
    /// l'appareil et la date d'une photo sont retirés ; son orientation reste.
    pub fn new(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_IMAGE_BYTES {
            return None;
        }
        let png = bytes.starts_with(PNG);
        let bytes = if png {
            clean_png(bytes)
        } else {
            clean_jpeg(bytes)
        }?;
        // L'orientation réécrite peut être plus longue que l'EXIF d'origine.
        (bytes.len() <= MAX_IMAGE_BYTES).then_some(Self { bytes, png })
    }

    /// Vignette d'une image que la sauvegarde n'a pas emportée.
    pub(crate) fn absent() -> Self {
        Self {
            bytes: ABSENT.to_vec(),
            png: true,
        }
    }

    /// Vrai pour la vignette d'une image absente, à signaler à l'écran. La fiche
    /// se lit et se modifie comme les autres.
    pub fn is_absent(&self) -> bool {
        self.bytes == ABSENT
    }

    /// Image sans contenu, à la place d'une image déjà vérifiée.
    pub(crate) fn stand_in(&self) -> Self {
        Self {
            bytes: Vec::new(),
            png: self.png,
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn mime(&self) -> &'static str {
        if self.png { "image/png" } else { "image/jpeg" }
    }
}

fn sized(width: u32, height: u32) -> bool {
    (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height)
}

fn number(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0, |n, b| (n << 8) | u32::from(*b))
}

fn clean_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut kept = PNG.to_vec();
    let mut rest = bytes.get(PNG.len()..)?;
    let (mut first, mut data) = (true, false);
    loop {
        let length = usize::try_from(number(rest.get(..4)?)).ok()?;
        let chunk = rest.get(..length.checked_add(12)?)?;
        let name = &chunk[4..8];
        if first {
            if name != b"IHDR"
                || length != 13
                || !sized(number(&chunk[8..12]), number(&chunk[12..16]))
            {
                return None;
            }
            first = false;
        } else if name == b"IHDR" {
            return None;
        }
        if PNG_KEPT.contains(&name) {
            kept.extend_from_slice(chunk);
        } else if name[0].is_ascii_uppercase() {
            // Morceau indispensable au décodage, inconnu ici.
            return None;
        }
        data |= name == b"IDAT";
        // Ce qui suit la fin est abandonné.
        if name == b"IEND" {
            return data.then_some(kept);
        }
        rest = &rest[chunk.len()..];
    }
}

fn clean_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut rest = bytes.strip_prefix(b"\xff\xd8")?;
    let mut kept = Vec::new();
    let mut orientation = None;
    let mut exif = false;
    let (mut frame, mut scan) = (false, false);
    loop {
        if *rest.first()? != 0xff {
            return None;
        }
        // Des octets de remplissage peuvent précéder un marqueur.
        let fill = rest.iter().take_while(|b| **b == 0xff).count();
        let marker = *rest.get(fill)?;
        rest = &rest[fill + 1..];
        match marker {
            0xd9 => break,
            0x00 | 0xd8 => return None,
            0x01 | 0xd0..=0xd7 => continue,
            _ => {}
        }
        let length = usize::try_from(number(rest.get(..2)?)).ok()?;
        let segment = rest.get(..length).filter(|s| s.len() >= 2)?;
        rest = &rest[length..];
        let body = &segment[2..];
        // Seul le premier EXIF compte : les relire tous coûterait sans limite.
        if marker == 0xe1 && !exif && body.starts_with(b"Exif\0\0") {
            exif = true;
            orientation = exif_orientation(body);
        }
        // Liste des seuls segments utiles au décodage : tout le reste part.
        let wanted = match marker {
            // Trames et tables.
            0xc0..=0xc7 | 0xc9..=0xcf | 0xda..=0xdf => true,
            // Profil de couleur et transformation Adobe : sans eux, les couleurs changent.
            0xe2 => body.starts_with(b"ICC_PROFILE\0"),
            0xee => body.starts_with(b"Adobe"),
            _ => false,
        };
        if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            let size = body.get(1..5)?;
            if !sized(number(&size[2..4]), number(&size[0..2])) {
                return None;
            }
            frame = true;
        }
        if wanted {
            kept.extend_from_slice(&[0xff, marker]);
            kept.extend_from_slice(segment);
        }
        if marker == 0xda {
            // Données compressées, jusqu'au prochain marqueur.
            let end = rest
                .windows(2)
                .position(|w| w[0] == 0xff && !matches!(w[1], 0x00 | 0xd0..=0xd7 | 0xff))?;
            kept.extend_from_slice(&rest[..end]);
            rest = &rest[end..];
            scan = true;
        }
    }
    if !(frame && scan) {
        return None;
    }
    let mut clean = b"\xff\xd8".to_vec();
    if let Some(orientation @ 2..=8) = orientation {
        // EXIF réduit à la seule orientation.
        clean.extend_from_slice(b"\xff\xe1\x00\x22Exif\0\0MM\x00\x2a\x00\x00\x00\x08");
        clean.extend_from_slice(b"\x00\x01\x01\x12\x00\x03\x00\x00\x00\x01\x00");
        clean.push(orientation);
        clean.extend_from_slice(&[0; 6]);
    }
    clean.extend(kept);
    clean.extend_from_slice(b"\xff\xd9");
    Some(clean)
}

fn exif_orientation(body: &[u8]) -> Option<u8> {
    let tiff = body.strip_prefix(b"Exif\0\0")?;
    let little = tiff.starts_with(b"II");
    if !little && !tiff.starts_with(b"MM") {
        return None;
    }
    let read = |at: usize, width: usize| -> Option<u32> {
        let mut bytes = tiff.get(at..at.checked_add(width)?)?.to_vec();
        if little {
            bytes.reverse();
        }
        Some(number(&bytes))
    };
    let directory = usize::try_from(read(4, 4)?).ok()?;
    let entries = usize::try_from(read(directory, 2)?).ok()?;
    // Un nombre d'entrées menteur s'arrête à la fin du segment.
    (0..entries)
        .map_while(|index| {
            let at = directory.checked_add(2 + 12 * index)?;
            Some((at, read(at, 2)?))
        })
        .find(|(_, tag)| *tag == 0x0112)
        .and_then(|(at, _)| u8::try_from(read(at + 8, 2)?).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La vignette passe les contrôles sans être réécrite.
    #[test]
    fn the_absent_picture_is_an_ordinary_picture() {
        let absent = Picture::absent();
        assert_eq!(Picture::new(absent.bytes()), Some(absent.clone()));
        assert!(absent.is_absent());
    }
}
