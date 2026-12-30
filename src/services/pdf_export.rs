//! Pure-Rust multi-page PDF exporter embedding real image XObjects via `lopdf`.

use std::path::Path;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Object, Stream};

use crate::models::{AppError, AppResult};

const A4_WIDTH_PT: f64 = 595.0;
const A4_HEIGHT_PT: f64 = 842.0;
const PAGE_MARGIN_PT: f64 = 24.0;

/// Contract for exporting scanned document pages into multi-page PDF documents.
pub trait PdfExporter: Send + Sync {
    /// Writes a multi-page PDF document from encoded page images and returns written byte count.
    fn export_images_to_pdf(&self, page_images: &[Vec<u8>], output_path: &Path) -> AppResult<u64>;
}

/// `lopdf`-based PDF exporter embedding `/Image` XObjects centered cleanly on A4 pages.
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
}

impl PdfExporter for LopdfExporter {
    fn export_images_to_pdf(&self, page_images: &[Vec<u8>], output_path: &Path) -> AppResult<u64> {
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
            let rgb = decoded.to_rgb8();
            let (img_w, img_h) = rgb.dimensions();

            let mut img_dict = Dictionary::new();
            img_dict.set("Type", Object::Name(b"XObject".to_vec()));
            img_dict.set("Subtype", Object::Name(b"Image".to_vec()));
            img_dict.set("Width", Object::Integer(i64::from(img_w)));
            img_dict.set("Height", Object::Integer(i64::from(img_h)));
            img_dict.set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
            img_dict.set("BitsPerComponent", Object::Integer(8));

            let img_stream = Stream::new(img_dict, rgb.into_raw());
            let img_id = doc.add_object(img_stream);

            let (draw_w, draw_h, offset_x, offset_y) = Self::fit_a4_rect(img_w, img_h);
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
                    Object::Real(A4_WIDTH_PT),
                    Object::Real(A4_HEIGHT_PT),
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
        let bytes_written = exporter.export_images_to_pdf(&[img1, img2], &pdf_path)?;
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

        let _ = std::fs::remove_dir_all(temp_dir);
        Ok(())
    }
}
