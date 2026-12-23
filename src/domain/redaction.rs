//! Copie d'une page destinée à l'envoi : redressée, masquée puis recadrée.
//!
//! Les zones s'appliquent aux pixels avant l'encodage : rien de ce qu'elles cachent
//! n'est dans le fichier produit, ni ses métadonnées. L'original n'est pas touché.
use super::{
    document::{PageEdit, Zone},
    picture::{MAX_SIDE, Picture},
};
use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgb, RgbImage,
    codecs::jpeg::JpegEncoder, imageops, imageops::FilterType,
};
use std::{io::Cursor, panic};

/// 4 096 pixels de côté, 16 bits par couleur et la transparence, avec de la marge.
const MAX_DECODING: u64 = 256 * 1024 * 1024;
const QUALITY: u8 = 85;

/// Page décodée en entier et redressée. `None` si elle ne se lit pas.
fn upright(picture: &Picture) -> Option<RgbImage> {
    let format = if picture.mime() == "image/png" {
        ImageFormat::Png
    } else {
        ImageFormat::Jpeg
    };
    // Un décodeur qui panique sur un fichier piégé ne doit pas fermer Memora.
    panic::catch_unwind(|| {
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        limits.max_alloc = Some(MAX_DECODING);
        let mut reader = ImageReader::with_format(Cursor::new(picture.bytes()), format);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().ok()?;
        let orientation = decoder.orientation().ok()?;
        let mut decoded = DynamicImage::from_decoder(decoder).ok()?;
        decoded.apply_orientation(orientation);
        Some(on_white(&decoded))
    })
    .ok()
    .flatten()
}

/// JPEG n'a pas de transparence : ce qui l'était devient blanc, comme le papier.
fn on_white(picture: &DynamicImage) -> RgbImage {
    if !picture.color().has_alpha() {
        return picture.to_rgb8();
    }
    let source = picture.to_rgba8();
    let mut flat = RgbImage::new(source.width(), source.height());
    for (from, to) in source.pixels().zip(flat.pixels_mut()) {
        let [r, g, b, a] = from.0.map(u32::from);
        let blend = |c: u32| ((c * a + 255 * (255 - a)) / 255) as u8;
        *to = Rgb([blend(r), blend(g), blend(b)]);
    }
    flat
}

/// Largeur et hauteur de la page redressée, celles où se placent les zones. `None`
/// si l'image ne se décode pas en entier.
pub fn size(picture: &Picture) -> Option<(u32, u32)> {
    upright(picture).map(|page| page.dimensions())
}

/// Image exacte à montrer puis à envoyer. La même page et les mêmes zones donnent
/// toujours les mêmes octets. `None` si la page ne se lit pas ou si une zone en sort.
pub fn outgoing(picture: &Picture, edit: &PageEdit) -> Option<Picture> {
    let mut page = upright(picture)?;
    let (width, height) = page.dimensions();
    if !edit.fits(width, height) {
        return None;
    }
    for Zone { x, y, w, h } in &edit.masks {
        for row in *y..y + h {
            for column in *x..x + w {
                page.put_pixel(column, row, Rgb([0, 0, 0]));
            }
        }
    }
    if let Some(Zone { x, y, w, h }) = edit.crop {
        page = imageops::crop_imm(&page, x, y, w, h).to_image();
    }
    loop {
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, QUALITY)
            .encode_image(&page)
            .ok()?;
        if let Some(ready) = Picture::new(&jpeg) {
            return Some(ready);
        }
        let (width, height) = page.dimensions();
        if width.max(height) < 64 {
            return None;
        }
        let shorter = |side: u32| (side * 3 / 4).max(1);
        page = imageops::resize(&page, shorter(width), shorter(height), FilterType::Triangle);
    }
}
