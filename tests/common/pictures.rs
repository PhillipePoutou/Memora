//! Images fictives, dessinées par les essais.
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use std::io::Cursor;

pub fn encoded(picture: RgbImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Vec::new();
    DynamicImage::ImageRgb8(picture)
        .write_to(&mut Cursor::new(&mut bytes), format)
        .unwrap();
    bytes
}

/// Page unie d'une nuance propre à chaque essai, 80 sur 60.
pub fn page(shade: u8) -> Vec<u8> {
    encoded(
        RgbImage::from_pixel(80, 60, Rgb([shade, 200, 200])),
        ImageFormat::Png,
    )
}

#[allow(dead_code)] // Chaque essai compile ce module pour lui.
pub fn pixels(bytes: &[u8]) -> RgbImage {
    image::load_from_memory(bytes).unwrap().to_rgb8()
}
