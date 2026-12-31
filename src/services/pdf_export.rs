//! Pure-Rust multi-page PDF exporter embedding JPEG `/DCTDecode` `/Image` XObjects via `lopdf`.

use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Object, Stream};

use crate::models::{AppError, AppResult};

const A4_WIDTH_PT: f64 = 595.0;
const A4_HEIGHT_PT: f64 = 842.0;
const PAGE_MARGIN_PT: f64 = 24.0;
const DEFAULT_PDF_JPEG_QUALITY: u8 = 94;

/// Contract for exporting scanned document pages into multi-page PDF documents.
pub trait PdfExporter: Send + Sync {
    /// Writes a multi-page PDF matching each page's photo aspect ratio with `/DCTDecode` compression.
    fn export_images_to_pdf(&self, page_images: &[Vec<u8>], output_path: &Path) -> AppResult<u64>;

    /// Writes a multi-page PDF choosing either photo-matched page geometry or standard A4 margins.
    fn export_images_to_pdf_with_mode(
        &self,
        page_images: &[Vec<u8>],
        output_path: &Path,
        match_photo_size: bool,
    ) -> AppResult<u64>;
}

/// `lopdf`-based PDF exporter embedding `/Image` XObjects with `/DCTDecode` JPEG compression.
#[derive(Debug, Default)]
pub struct LopdfExporter;

impl LopdfExporter {
    /// Computes aspect-preserving `(draw_w, draw_h, offset_x, offset_y)` inside A4 margins.
    fn fit_a4_rect(img_w: u32, img_h: u32) -> (f64, f64, f64, f64) {
        let max_w = A4_WIDTH_PT - (PAGE_MARGIN_PT * 2.0);
        let max_h = A4_HEIGHT_PT - (PAGE_MARGIN_PT * 2.0);
        let iw = f64::from(img_w.max(1));
        let ih = f64::from(img_h.max(1));
        let scale = (max_w / iw).min(max_h / ih);
        let draw_w = iw * scale;
        let draw_h = ih * scale;
        let offset_x = (A4_WIDTH_PT - draw_w) / 2.0;
        let offset_y = (A4_HEIGHT_PT - draw_h) / 2.0;
        (draw_w, draw_h, offset_x, offset_y)
    }

    /// Computes edge-to-edge PDF page dimensions matching the photo's exact aspect ratio.
    fn match_photo_page(img_w: u32, img_h: u32) -> (f64, f64) {
        let iw = f64::from(img_w.max(1));
        let ih = f64::from(img_h.max(1));
        if iw <= ih {
            let page_w = A4_WIDTH_PT;
            let page_h = page_w * (ih / iw);
            (page_w, page_h)
        } else {
            let page_w = A4_HEIGHT_PT;
            let page_h = page_w * (ih / iw);
            (page_w, page_h)
        }
    }
}

impl PdfExporter for LopdfExporter {
    fn export_images_to_pdf(&self, page_images: &[Vec<u8>], output_path: &Path) -> AppResult<u64> {
        self.export_images_to_pdf_with_mode(page_images, output_path, true)
    }

    fn export_images_to_pdf_with_mode(
        &self,
        page_images: &[Vec<u8>],
        output_path: &Path,
        match_photo_size: bool,
    ) -> AppResult<u64> {
        if page_images.is_empty() {
            return Err(AppError::Validation(
                "Cannot export PDF without at least one page".into(),
            ));
        }

        let mut doc = lopdf::Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut page_ids = Vec::with_capacity(page_images.len());

        for image_bytes in page_images {
            let decoded = image::load_from_memory(image_bytes)?;
            let is_luma = matches!(
                decoded,
                image::DynamicImage::ImageLuma8(_) | image::DynamicImage::ImageLumaA8(_)
            );
            let mut jpeg_buf = Vec::new();
            let mut enc = JpegEncoder::new_with_quality(&mut jpeg_buf, DEFAULT_PDF_JPEG_QUALITY);
            let (img_w, img_h, color_space) = if is_luma {
                let luma = decoded.to_luma8();
                let (w, h) = luma.dimensions();
                enc.encode(luma.as_raw(), w, h, image::ExtendedColorType::L8)?;
                (w, h, b"DeviceGray".as_slice())
            } else {
                let rgb = decoded.to_rgb8();
                let (w, h) = rgb.dimensions();
                enc.encode(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)?;
                (w, h, b"DeviceRGB".as_slice())
            };

            let mut img_dict = Dictionary::new();
            img_dict.set("Type", Object::Name(b"XObject".to_vec()));
            img_dict.set("Subtype", Object::Name(b"Image".to_vec()));
            img_dict.set("Width", Object::Integer(i64::from(img_w)));
            img_dict.set("Height", Object::Integer(i64::from(img_h)));
            img_dict.set("ColorSpace", Object::Name(color_space.to_vec()));
            img_dict.set("BitsPerComponent", Object::Integer(8));
            img_dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));

            let img_stream = Stream::new(img_dict, jpeg_buf);
            let img_id = doc.add_object(img_stream);

            let (media_w, media_h, draw_w, draw_h, offset_x, offset_y) = if match_photo_size {
                let (pw, ph) = Self::match_photo_page(img_w, img_h);
                (pw, ph, pw, ph, 0.0, 0.0)
            } else {
                let (dw, dh, ox, oy) = Self::fit_a4_rect(img_w, img_h);
                (A4_WIDTH_PT, A4_HEIGHT_PT, dw, dh, ox, oy)
            };

            let content = Content {
                operations: vec![
                    Operation::new("q", vec![]),
                    Operation::new(
                        "cm",
                        vec![
                            Object::Real(draw_w),
                            Object::Real(0.0),
                            Object::Real(0.0),
                            Object::Real(draw_h),
                            Object::Real(offset_x),
                            Object::Real(offset_y),
                        ],
                    ),
                    Operation::new("Do", vec![Object::Name(b"Im0".to_vec())]),
                    Operation::new("Q", vec![]),
                ],
            };
            let content_bytes = content
                .encode()
                .map_err(|e| AppError::Pdf(format!("Failed encoding PDF content stream: {e}")))?;
            let content_id = doc.add_object(Stream::new(Dictionary::new(), content_bytes));

            let mut xobject_dict = Dictionary::new();
            xobject_dict.set("Im0", Object::Reference(img_id));
            let mut resources = Dictionary::new();
            resources.set("XObject", Object::Dictionary(xobject_dict));

            let mut page_dict = Dictionary::new();
            page_dict.set("Type", Object::Name(b"Page".to_vec()));
            page_dict.set("Parent", Object::Reference(pages_id));
            page_dict.set(
                "MediaBox",
                vec![
                    Object::Integer(0),
                    Object::Integer(0),
                    Object::Real(media_w),
                    Object::Real(media_h),
                ],
            );
            page_dict.set("Resources", Object::Dictionary(resources));
            page_dict.set("Contents", Object::Reference(content_id));

            let page_id = doc.add_object(page_dict);
            page_ids.push(Object::Reference(page_id));
        }

        let count = i64::try_from(page_ids.len())
            .map_err(|_| AppError::Pdf("Page count overflow".into()))?;
        let mut pages = Dictionary::new();
        pages.set("Type", Object::Name(b"Pages".to_vec()));
        pages.set("Kids", page_ids);
        pages.set("Count", count);
        doc.objects.insert(pages_id, Object::Dictionary(pages));

        let mut catalog = Dictionary::new();
        catalog.set("Type", Object::Name(b"Catalog".to_vec()));
        catalog.set("Pages", Object::Reference(pages_id));
        let catalog_id = doc.add_object(catalog);
        doc.trailer.set("Root", catalog_id);
        doc.compress();

        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        doc.save(output_path)
            .map_err(|e| AppError::Pdf(format!("Failed saving PDF: {e}")))?;

        let meta = std::fs::metadata(output_path)?;
        Ok(meta.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::image_pipeline::PureRustImageProcessor;

    #[test]
    fn exports_multipage_pdf_with_embedded_image_xobjects() -> AppResult<()> {
        let img1 = PureRustImageProcessor::generate_sample_scan_png(300, 400)?;
        let img2 = PureRustImageProcessor::generate_sample_scan_png(500, 350)?;

        let temp_dir = std::env::temp_dir().join(format!("pindain_pdf_test_{}", uuid::Uuid::new_v4()));
        let pdf_path = temp_dir.join("export_test.pdf");
        let exporter = LopdfExporter;
        let bytes_written = exporter.export_images_to_pdf(&[img1.clone(), img2.clone()], &pdf_path)?;
        assert!(bytes_written > 0);

        let reloaded = lopdf::Document::load(&pdf_path)
            .map_err(|e| AppError::Pdf(format!("reload pdf failed: {e}")))?;
        assert_eq!(reloaded.get_pages().len(), 2);

        let image_xobjects = reloaded
            .objects
            .values()
            .filter(|obj| {
                obj.as_stream()
                    .ok()
                    .and_then(|s| s.dict.get(b"Subtype").ok())
                    .and_then(|o| o.as_name().ok())
                    == Some(b"Image")
            })
            .count();
        assert_eq!(image_xobjects, 2);

        let a4_path = temp_dir.join("export_a4_test.pdf");
        let a4_bytes = exporter.export_images_to_pdf_with_mode(&[img1, img2], &a4_path, false)?;
        assert!(a4_bytes > 0);

        let _ = std::fs::remove_dir_all(temp_dir);
        Ok(())
    }
}
