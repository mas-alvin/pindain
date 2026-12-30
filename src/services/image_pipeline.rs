//! Pure-Rust document scan image processing pipeline (load, crop, rotate, enhance, thumbnail).

use std::io::Cursor;
use std::path::Path;

use base64::Engine as _;
use image::{DynamicImage, GenericImageView, ImageFormat};

use crate::models::{
    AppError, AppResult, FilterPreset, QuadPoints, SelectionRect, SupportedImageFormat,
};

/// Contract for image loading, enhancement, cropping, thumbnailing, and encoding.
pub trait ImageProcessor: Send + Sync {
    /// Reads and validates an image file from disk, returning normalized PNG bytes.
    fn load_validated_image(&self, path: &Path) -> AppResult<Vec<u8>>;

    /// Crops a rectangular region from encoded image bytes and returns PNG bytes.
    fn crop_rect(&self, image_bytes: &[u8], rect: &SelectionRect) -> AppResult<Vec<u8>>;

    /// Crops using normalized `[0.0, 1.0]` bounding corners and returns PNG bytes.
    fn crop_normalized_quad(&self, image_bytes: &[u8], quad: &QuadPoints) -> AppResult<Vec<u8>>;

    /// Applies rotation (`0/90/180/270`) and a document scan filter preset, returning PNG bytes.
    fn enhance_page(
        &self,
        image_bytes: &[u8],
        rotation_deg: u16,
        filter: FilterPreset,
    ) -> AppResult<Vec<u8>>;

    /// Scales an image down preserving aspect ratio for workspace card thumbnails.
    fn make_thumbnail_png(&self, image_bytes: &[u8], max_edge: u32) -> AppResult<Vec<u8>>;

    /// Encodes image bytes to base64 string without `data:image/...` prefix.
    fn encode_base64(&self, image_bytes: &[u8]) -> String;

    /// Encodes PNG bytes into a `data:image/png;base64,...` URL for UI preview.
    fn to_png_data_url(&self, png_bytes: &[u8]) -> String;
}

/// Pure-Rust implementation backed by `image` and `imageproc`.
#[derive(Debug, Default)]
pub struct PureRustImageProcessor;

impl PureRustImageProcessor {
    /// Encodes a `DynamicImage` into PNG bytes cleanly.
    pub fn encode_png(img: &DynamicImage) -> AppResult<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        img.write_to(&mut cursor, ImageFormat::Png)?;
        Ok(cursor.into_inner())
    }

    /// Creates a clean synthetic sample scan page PNG (useful for tests & demo scan).
    pub fn generate_sample_scan_png(width: u32, height: u32) -> AppResult<Vec<u8>> {
        let mut buf = image::RgbImage::from_pixel(width, height, image::Rgb([248, 250, 252]));
        // Top teal header bar
        for y in 20..52.min(height) {
            for x in 24..width.saturating_sub(24) {
                buf.put_pixel(x, y, image::Rgb([25, 188, 170]));
            }
        }
        // Simulated text blocks
        for line_idx in 0..6 {
            let y0 = 78 + line_idx * 28;
            if y0 + 10 >= height {
                break;
            }
            let line_w = width.saturating_sub(48 + (line_idx % 3) * 40);
            for y in y0..y0 + 8 {
                for x in 24..24 + line_w {
                    buf.put_pixel(x, y, image::Rgb([52, 58, 64]));
                }
            }
        }
        Self::encode_png(&DynamicImage::ImageRgb8(buf))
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
                let binary = imageproc::contrast::threshold(
                    &gray,
                    thresh,
                    imageproc::contrast::ThresholdType::Binary,
                );
                DynamicImage::ImageLuma8(binary)
            }
            FilterPreset::AutoEnhance => img.adjust_contrast(22.0),
            FilterPreset::MagicColor => {
                let contrasted = img.adjust_contrast(32.0);
                let mut rgb = contrasted.to_rgb8();
                for pixel in rgb.pixels_mut() {
                    let avg =
                        (u16::from(pixel[0]) + u16::from(pixel[1]) + u16::from(pixel[2])) / 3;
                    if avg > 215 {
                        *pixel = image::Rgb([255, 255, 255]);
                    }
                }
                DynamicImage::ImageRgb8(rgb)
            }
        }
    }
}

impl ImageProcessor for PureRustImageProcessor {
    fn load_validated_image(&self, path: &Path) -> AppResult<Vec<u8>> {
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if !SupportedImageFormat::is_supported_extension(ext) {
            return Err(AppError::Validation(format!(
                "Unsupported image extension: .{ext}"
            )));
        }
        let raw = std::fs::read(path)?;
        let decoded = image::load_from_memory(&raw)?;
        Self::encode_png(&decoded)
    }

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

    fn crop_normalized_quad(&self, image_bytes: &[u8], quad: &QuadPoints) -> AppResult<Vec<u8>> {
        let img = image::load_from_memory(image_bytes)?;
        let (img_w, img_h) = img.dimensions();
        let min_x = quad
            .top_left
            .x
            .min(quad.bottom_left.x)
            .clamp(0.0, 1.0);
        let max_x = quad
            .top_right
            .x
            .max(quad.bottom_right.x)
            .clamp(0.0, 1.0);
        let min_y = quad
            .top_left
            .y
            .min(quad.top_right.y)
            .clamp(0.0, 1.0);
        let max_y = quad
            .bottom_left
            .y
            .max(quad.bottom_right.y)
            .clamp(0.0, 1.0);

        let x = ((min_x * img_w as f32).floor() as u32).min(img_w.saturating_sub(1));
        let y = ((min_y * img_h as f32).floor() as u32).min(img_h.saturating_sub(1));
        let right = ((max_x * img_w as f32).ceil() as u32).clamp(x + 1, img_w);
        let bottom = ((max_y * img_h as f32).ceil() as u32).clamp(y + 1, img_h);
        let cropped = img.crop_imm(x, y, right - x, bottom - y);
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

    fn make_thumbnail_png(&self, image_bytes: &[u8], max_edge: u32) -> AppResult<Vec<u8>> {
        let img = image::load_from_memory(image_bytes)?;
        let thumb = img.thumbnail(max_edge.max(32), max_edge.max(32));
        Self::encode_png(&thumb)
    }

    fn encode_base64(&self, image_bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(image_bytes)
    }

    fn to_png_data_url(&self, png_bytes: &[u8]) -> String {
        format!("data:image/png;base64,{}", self.encode_base64(png_bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_and_enhance_pipeline_works_across_filters() -> AppResult<()> {
        let proc = PureRustImageProcessor;
        let sample = PureRustImageProcessor::generate_sample_scan_png(400, 300)?;

        let too_small = SelectionRect {
            x: 10.0,
            y: 10.0,
            width: 3.0,
            height: 20.0,
            ..Default::default()
        };
        assert!(proc.crop_rect(&sample, &too_small).is_err());

        let valid_rect = SelectionRect {
            x: 20.0,
            y: 20.0,
            width: 160.0,
            height: 120.0,
            ..Default::default()
        };
        let cropped = proc.crop_rect(&sample, &valid_rect)?;
        let decoded = image::load_from_memory(&cropped)?;
        assert_eq!(decoded.dimensions(), (160, 120));

        for filter in [
            FilterPreset::Original,
            FilterPreset::AutoEnhance,
            FilterPreset::MagicColor,
            FilterPreset::Grayscale,
            FilterPreset::BlackAndWhite,
        ] {
            let out = proc.enhance_page(&cropped, 90, filter)?;
            let rot_img = image::load_from_memory(&out)?;
            assert_eq!(rot_img.dimensions(), (120, 160));
        }
        Ok(())
    }
}
