//! Photo ou dessin choisi par l'élève, ramené dans les bornes d'une fiche (#48). Le
//! calcul est lourd : il se fait hors du fil d'affichage.
use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgb, RgbImage,
    codecs::jpeg::JpegEncoder, imageops::FilterType,
};
use memora::domain::sheet::Picture;
use std::{io::Cursor, panic};

/// Fichier lu au plus, avant réduction.
pub const MAX_SOURCE_BYTES: usize = 40 * 1024 * 1024;
/// Côté accepté au plus à la lecture, et mémoire du décodage.
const MAX_SOURCE_SIDE: u32 = 12_000;
const MAX_DECODING: u64 = 512 * 1024 * 1024;
/// Côté d'une image réduite : assez pour une page A4 lisible.
const REDUCED_SIDE: u32 = 2048;

pub const WRONG_KIND: &str = "seules les images PNG et JPEG sont acceptées";
pub const UNREADABLE: &str = "cette image est illisible ou trop grande";

/// L'image telle quelle si elle tient dans les bornes, réduite sinon. Jamais de
/// panique : un fichier abîmé donne un message.
pub fn prepare(bytes: &[u8]) -> Result<Picture, &'static str> {
    panic::catch_unwind(|| fitted(bytes)).unwrap_or(Err(UNREADABLE))
}

fn fitted(bytes: &[u8]) -> Result<Picture, &'static str> {
    let format = image::guess_format(bytes).map_err(|_| WRONG_KIND)?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return Err(WRONG_KIND);
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(MAX_DECODING);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| UNREADABLE)?;
    let orientation = decoder.orientation().map_err(|_| UNREADABLE)?;
    // Décodée en entier avant tout : une image abîmée n'entre pas dans une fiche.
    let mut decoded = DynamicImage::from_decoder(decoder).map_err(|_| UNREADABLE)?;
    if let Some(picture) = Picture::new(bytes) {
        return Ok(picture);
    }
    // Réencodée, elle perd son EXIF : son orientation s'applique aux pixels.
    decoded.apply_orientation(orientation);
    let mut side = REDUCED_SIDE.min(decoded.width().max(decoded.height()));
    while side >= 64 {
        let smaller = if decoded.width().max(decoded.height()) > side {
            decoded.resize(side, side, FilterType::Triangle)
        } else {
            decoded.clone()
        };
        // Un dessin reste net en PNG, s'il y tient.
        if format == ImageFormat::Png {
            let mut png = Vec::new();
            let written = smaller.write_to(&mut Cursor::new(&mut png), ImageFormat::Png);
            if written.is_ok()
                && let Some(picture) = Picture::new(&png)
            {
                return Ok(picture);
            }
        }
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, 85)
            .encode_image(&on_white(&smaller))
            .map_err(|_| UNREADABLE)?;
        if let Some(picture) = Picture::new(&jpeg) {
            return Ok(picture);
        }
        side = side * 3 / 4;
    }
    Err(UNREADABLE)
}

/// JPEG n'a pas de transparence : ce qui l'était devient blanc, comme le papier.
fn on_white(picture: &DynamicImage) -> RgbImage {
    let source = picture.to_rgba8();
    let mut flat = RgbImage::new(source.width(), source.height());
    for (from, to) in source.pixels().zip(flat.pixels_mut()) {
        let [r, g, b, a] = from.0.map(u32::from);
        let blend = |c: u32| ((c * a + 255 * (255 - a)) / 255) as u8;
        *to = Rgb([blend(r), blend(g), blend(b)]);
    }
    flat
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use memora::domain::sheet::{MAX_IMAGE_BYTES, MAX_SIDE};

    /// Image bruitée, qui se compresse mal, comme une photo.
    pub fn noise(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let mut seed = 7_u32;
        let picture = RgbImage::from_fn(width, height, |_, _| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            Rgb([(seed >> 8) as u8, (seed >> 16) as u8, (seed >> 24) as u8])
        });
        let mut bytes = Vec::new();
        DynamicImage::ImageRgb8(picture)
            .write_to(&mut Cursor::new(&mut bytes), format)
            .unwrap();
        bytes
    }

    fn size(picture: &Picture) -> (u32, u32) {
        let read = image::load_from_memory(picture.bytes()).unwrap();
        (read.width(), read.height())
    }

    #[test]
    fn a_small_picture_is_kept_and_a_large_one_reduced() {
        let small = noise(40, 30, ImageFormat::Png);
        assert_eq!(prepare(&small).unwrap(), Picture::new(&small).unwrap());

        for format in [ImageFormat::Png, ImageFormat::Jpeg] {
            let large = noise(1400, 900, format);
            assert!(large.len() > MAX_IMAGE_BYTES);
            let reduced = prepare(&large).unwrap();
            assert!(reduced.bytes().len() <= MAX_IMAGE_BYTES);
            let (width, height) = size(&reduced);
            assert!(width <= MAX_SIDE && width > height && height > 64);
        }
    }

    #[test]
    fn what_is_not_a_readable_picture_is_refused() {
        assert_eq!(prepare(b"du texte"), Err(WRONG_KIND));
        assert_eq!(prepare(b""), Err(WRONG_KIND));
        assert_eq!(prepare(b"GIF89a......"), Err(WRONG_KIND));
        let png = noise(40, 30, ImageFormat::Png);
        assert_eq!(prepare(&png[..png.len() / 2]), Err(UNREADABLE));
        let jpeg = noise(40, 30, ImageFormat::Jpeg);
        assert_eq!(prepare(&jpeg[..12]), Err(UNREADABLE));
    }
}
