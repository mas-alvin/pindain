//! Pure-Rust document scan image processing pipeline (crop, rotation, enhancement filters).

use base64::Engine as _;
use image::{DynamicImage, GenericImageView, ImageFormat, Luma};
use std::io::Cursor;

use crate::models::{AppError, AppResult, FilterPreset, SelectionRect};

/// Contract for image enhancement, cropping, and encoding.
pub trait ImageProcessor: Send + Sync {
    /// Crops a rectangular region from encoded image bytes and returns PNG bytes.
    fn crop_rect(&self, image_bytes: &[u8], rect: &SelectionRect) -> AppResult<Vec<u8>>;

    /// Applies rotation (`0/90/180/270`) and a document scan filter preset, returning PNG bytes.
    fn enhance_page(
        &self,
        image_bytes: &[u8],
        rotation_deg: u16,
        filter: FilterPreset,
    ) -> AppResult<Vec<u8>>;

    /// Encodes image bytes to base64 PNG string without `data:image/...` prefix.
    fn encode_base64(&self, image_bytes: &[u8]) -> String;
}

/// Pure-Rust implementation backed by `image` and `imageproc`.
#[derive(Debug, Default)]
pub struct PureRustImageProcessor;

impl PureRustImageProcessor {
    fn encode_png(img: &DynamicImage) -> AppResult<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        img.write_to(&mut cursor, ImageFormat::Png)?;
        Ok(cursor.into_inner())
    }

    fn apply_rotation(img: DynamicImage, rotation_deg: u16) -> DynamicImage {
        match rotation_deg % 360 {
            90 => img.rotate90(),
            180 => img.rotate180(),
            270 => img.rotate270(),
            _ => img,
        }
    }

    fn apply_filter(img: DynamicImage, filter: FilterPreset) -> DynamicImage {
        match filter {
            FilterPreset::Original => img,
            FilterPreset::Grayscale => DynamicImage::ImageLuma8(img.to_luma8()),
            FilterPreset::BlackAndWhite => {
                let gray = img.to_luma8();
                let thresh = imageproc::contrast::otsu_level(&gray);
                let binary =
                    imageproc::contrast::threshold(&gray, thresh, imageproc::contrast::ThresholdType::Binary);
                DynamicImage::ImageLuma8(binary)
            }
            FilterPreset::AutoEnhance => img.adjust_contrast(22.0),
            FilterPreset::MagicColor => {
                let contrasted = img.adjust_contrast(30.0);
                let mut rgb = contrasted.to_rgb8();
                for pixel in rgb.pixels_mut() {
                    let avg = (u16::from(pixel[0]) + u16::from(pixel[1]) + u16::from(pixel[2])) / 3;
                    if avg > 215 {
                        *pixel = image::Rgb([255, 255, 255]);
                    }
                }
                let _ = Luma([0u8]);
                DynamicImage::ImageRgb8(rgb)
            }
        }
    }
}

impl ImageProcessor for PureRustImageProcessor {
    fn crop_rect(&self, image_bytes: &[u8], rect: &SelectionRect) -> AppResult<Vec<u8>> {
        if !rect.is_valid_selection() {
            return Err(AppError::Validation(
                "Selection rectangle must be larger than 3x3 pixels".into(),
            ));
        }
        let img = image::load_from_memory(image_bytes)?;
        let (img_w, img_h) = img.dimensions();
        let x = (rect.x.max(0.0) as u32).min(img_w.saturating_sub(1));
        let y = (rect.y.max(0.0) as u32).min(img_h.saturating_sub(1));
        let w = (rect.width.round() as u32).clamp(1, img_w.saturating_sub(x).max(1));
        let h = (rect.height.round() as u32).clamp(1, img_h.saturating_sub(y).max(1));
        let cropped = img.crop_imm(x, y, w, h);
        Self::encode_png(&cropped)
    }

    fn enhance_page(
        &self,
        image_bytes: &[u8],
        rotation_deg: u16,
        filter: FilterPreset,
    ) -> AppResult<Vec<u8>> {
        let img = image::load_from_memory(image_bytes)?;
        let rotated = Self::apply_rotation(img, rotation_deg);
        let filtered = Self::apply_filter(rotated, filter);
        Self::encode_png(&filtered)
    }

    fn encode_base64(&self, image_bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(image_bytes)
    }
}
