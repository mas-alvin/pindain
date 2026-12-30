//! Pure-Rust PDF export pipeline backed by `lopdf`.

use std::path::Path;

use crate::models::{AppError, AppResult};

/// Contract for exporting scanned document pages into multi-page PDF documents.
pub trait PdfExporter: Send + Sync {
    /// Writes a multi-page PDF document from encoded page images and returns written byte count.
    fn export_images_to_pdf(&self, page_images: &[Vec<u8>], output_path: &Path) -> AppResult<u64>;
}

/// `lopdf`-based PDF exporter (clean-room foundation; full image XObject embedding wired in Phase 4).
#[derive(Debug, Default)]
pub struct LopdfExporter;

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

        for _image_bytes in page_images {
            let content_id = doc.add_object(lopdf::Stream::new(
                lopdf::Dictionary::new(),
                Vec::new(),
            ));
            let mut page_dict = lopdf::Dictionary::new();
            page_dict.set("Type", "Page");
            page_dict.set("Parent", pages_id);
            page_dict.set(
                "MediaBox",
                vec![
                    lopdf::Object::Integer(0),
                    lopdf::Object::Integer(0),
                    lopdf::Object::Integer(595),
                    lopdf::Object::Integer(842),
                ],
            );
            page_dict.set("Contents", content_id);
            let page_id = doc.add_object(page_dict);
            page_ids.push(lopdf::Object::Reference(page_id));
        }

        let count = i64::try_from(page_ids.len())
            .map_err(|_| AppError::Pdf("Page count overflow".into()))?;
        let mut pages = lopdf::Dictionary::new();
        pages.set("Type", "Pages");
        pages.set("Kids", page_ids);
        pages.set("Count", count);
        doc.objects.insert(pages_id, lopdf::Object::Dictionary(pages));

        let mut catalog = lopdf::Dictionary::new();
        catalog.set("Type", "Catalog");
        catalog.set("Pages", pages_id);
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
