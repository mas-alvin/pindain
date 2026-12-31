//! Pure-Rust Microsoft Word (`.docx`) exporter embedding crisp scan pages and extracted OCR paragraphs.

use std::io::Write;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ExtendedColorType};
use zip::write::{SimpleFileOptions, ZipWriter};
use zip::CompressionMethod;

use crate::models::{AppError, AppResult};

/// A single scanned page paired with optional editable OCR text for Word export.
#[derive(Debug, Clone)]
pub struct DocxPageInput {
    pub image_bytes: Vec<u8>,
    pub ocr_text: String,
}

/// Pure-Rust Office Open XML (`.docx`) generator powered by `zip` + `image`.
#[derive(Debug, Default)]
pub struct DocxExporter;

impl DocxExporter {
    /// Exports scanned pages into a valid `.docx` document playable cleanly in Microsoft Word & LibreOffice.
    /// Includes full-width clean page images followed cleanly by editable recognized OCR paragraphs when present.
    pub fn export_pages_to_docx(
        &self,
        title: &str,
        pages: &[DocxPageInput],
        output_path: &Path,
    ) -> AppResult<u64> {
        if pages.is_empty() {
            return Err(AppError::Validation(
                "Cannot export Word document without at least one page".into(),
            ));
        }

        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let file = std::fs::File::create(output_path)?;
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let mut encoded_imgs: Vec<(String, String, u32, u32, Vec<u8>)> =
            Vec::with_capacity(pages.len());
        for (idx, p) in pages.iter().enumerate() {
            let decoded = image::load_from_memory(&p.image_bytes)?;
            let mut jpg = Vec::new();
            let mut enc = JpegEncoder::new_with_quality(&mut jpg, 94);
            let (w, h) = match decoded {
                DynamicImage::ImageLuma8(_) | DynamicImage::ImageLumaA8(_) => {
                    let g = decoded.to_luma8();
                    let dims = g.dimensions();
                    enc.encode(g.as_raw(), dims.0, dims.1, ExtendedColorType::L8)?;
                    dims
                }
                other => {
                    let rgb = other.to_rgb8();
                    let dims = rgb.dimensions();
                    enc.encode(rgb.as_raw(), dims.0, dims.1, ExtendedColorType::Rgb8)?;
                    dims
                }
            };
            let rel_id = format!("rId{}", idx + 10);
            let media_name = format!("word/media/page_{}.jpg", idx + 1);
            encoded_imgs.push((rel_id, media_name, w.max(1), h.max(1), jpg));
        }

        zip.start_file("[Content_Types].xml", opts)
            .map_err(|e| AppError::Pdf(format!("DOCX zip write error: {e}")))?;
        zip.write_all(CONTENT_TYPES_XML.as_bytes())?;

        zip.start_file("_rels/.rels", opts)
            .map_err(|e| AppError::Pdf(format!("DOCX zip write error: {e}")))?;
        zip.write_all(ROOT_RELS_XML.as_bytes())?;

        let mut doc_rels = String::from(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
"#,
        );
        for (rel_id, media_name, _, _, _) in &encoded_imgs {
            let target = media_name.trim_start_matches("word/");
            doc_rels.push_str(&format!(
                "  <Relationship Id=\"{rel_id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"{target}\"/>\n"
            ));
        }
        doc_rels.push_str("</Relationships>");

        zip.start_file("word/_rels/document.xml.rels", opts)
            .map_err(|e| AppError::Pdf(format!("DOCX zip write error: {e}")))?;
        zip.write_all(doc_rels.as_bytes())?;

        zip.start_file("word/styles.xml", opts)
            .map_err(|e| AppError::Pdf(format!("DOCX zip write error: {e}")))?;
        zip.write_all(STYLES_XML.as_bytes())?;

        let doc_xml = build_document_xml(title, pages, &encoded_imgs);
        zip.start_file("word/document.xml", opts)
            .map_err(|e| AppError::Pdf(format!("DOCX zip write error: {e}")))?;
        zip.write_all(doc_xml.as_bytes())?;

        for (_, media_name, _, _, jpg) in &encoded_imgs {
            zip.start_file(media_name.as_str(), opts)
                .map_err(|e| AppError::Pdf(format!("DOCX media error: {e}")))?;
            zip.write_all(jpg)?;
        }

        let inner_file = zip
            .finish()
            .map_err(|e| AppError::Pdf(format!("DOCX zip finish error: {e}")))?;
        inner_file.sync_all()?;
        let len = std::fs::metadata(output_path).map(|m| m.len()).unwrap_or(0);
        Ok(len)
    }
}

fn build_document_xml(
    title: &str,
    pages: &[DocxPageInput],
    encoded_imgs: &[(String, String, u32, u32, Vec<u8>)],
) -> String {
    // A4 page content width (11906 - 2*900 twips = 10106 twips ≈ 6428910 EMU, max height ≈ 9000000 EMU).
    let max_cx: i64 = 6_250_000;
    let max_cy: i64 = 8_750_000;

    let mut body = String::new();
    let has_any_ocr = pages.iter().any(|p| !p.ocr_text.trim().is_empty());

    // Emit editable OCR paragraphs first when recognized text exists so the Word file opens immediately editable,
    // followed by the clean color-scanned reference page(s).
    if has_any_ocr {
        body.push_str(&xml_heading_para(title));
        for (idx, p) in pages.iter().enumerate() {
            if pages.len() > 1 {
                body.push_str(&xml_sub_para(&format!("Halaman {}", idx + 1)));
            }
            for raw_line in p.ocr_text.lines() {
                body.push_str(&xml_text_para(raw_line));
            }
            if idx + 1 < pages.len() {
                body.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
            }
        }
        body.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
    }

    for (idx, (rel_id, _, w, h, _)) in encoded_imgs.iter().enumerate() {
        let wi = i64::from(*w);
        let hi = i64::from(*h);
        let (cx, cy) = if wi * max_cy >= hi * max_cx {
            let cx = max_cx;
            let cy = (cx * hi) / wi.max(1);
            (cx, cy)
        } else {
            let cy = max_cy;
            let cx = (cy * wi) / hi.max(1);
            (cx, cy)
        };
        let pic_id = idx + 1;
        body.push_str(&xml_image_para(pic_id, rel_id, cx, cy));
        if idx + 1 < encoded_imgs.len() {
            body.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
        }
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
            xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
            xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">
  <w:body>
    {body}
    <w:sectPr>
      <w:pgSz w:w="11906" w:h="16838"/>
      <w:pgMar w:top="720" w:right="840" w:bottom="720" w:left="840"/>
    </w:sectPr>
  </w:body>
</w:document>"#
    )
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

fn xml_heading_para(text: &str) -> String {
    let esc = escape_xml(text.trim());
    format!(
        r#"<w:p><w:pPr><w:spacing w:after="140"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val="28"/><w:color w:val="1F2329"/></w:rPr><w:t xml:space="preserve">{esc}</w:t></w:r></w:p>"#
    )
}

fn xml_sub_para(text: &str) -> String {
    let esc = escape_xml(text.trim());
    format!(
        r#"<w:p><w:pPr><w:spacing w:before="120" w:after="80"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val="20"/><w:color w:val="646A73"/></w:rPr><w:t xml:space="preserve">{esc}</w:t></w:r></w:p>"#
    )
}

fn xml_text_para(line: &str) -> String {
    let esc = escape_xml(line);
    if esc.is_empty() {
        r#"<w:p><w:pPr><w:spacing w:after="60"/></w:pPr></w:p>"#.to_string()
    } else {
        format!(
            r#"<w:p><w:pPr><w:spacing w:after="60" w:line="264" w:lineRule="auto"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/></w:rPr><w:t xml:space="preserve">{esc}</w:t></w:r></w:p>"#
        )
    }
}

fn xml_image_para(pic_id: usize, rel_id: &str, cx: i64, cy: i64) -> String {
    format!(
        r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{pic_id}" name="ScanPage{pic_id}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{pic_id}" name="page_{pic_id}.jpg"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rel_id}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
    )
}

const CONTENT_TYPES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-officedocument.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="jpg" ContentType="image/jpeg"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#;

const ROOT_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const STYLES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
    <w:rPr>
      <w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/>
      <w:sz w:val="22"/>
    </w:rPr>
  </w:style>
</w:styles>"#;

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn docx_exporter_writes_valid_zip_with_media_and_escaped_text() -> AppResult<()> {
        let dir = std::env::temp_dir().join(format!("pindain_docx_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        let out_docx = dir.join("Surat_Test.docx");

        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(120, 160, Rgb([250, 250, 250])));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)?;

        let written = DocxExporter.export_pages_to_docx(
            "Surat & Pernyataan <Test>",
            &[DocxPageInput {
                image_bytes: png,
                ocr_text: "Nama : Alfianshoh & Rekan\nUniversitas Islam Madura".to_string(),
            }],
            &out_docx,
        )?;
        assert!(written > 500 && out_docx.exists());

        let reader = std::fs::File::open(&out_docx)?;
        let mut archive = zip::ZipArchive::new(reader)
            .map_err(|e| AppError::Pdf(format!("zip open error: {e}")))?;
        let mut doc_xml = String::new();
        let mut xml_entry = archive
            .by_name("word/document.xml")
            .map_err(|e| AppError::Pdf(format!("missing document.xml: {e}")))?;
        std::io::Read::read_to_string(&mut xml_entry, &mut doc_xml)?;
        assert!(doc_xml.contains("Alfianshoh &amp; Rekan"));
        assert!(doc_xml.contains("Surat &amp; Pernyataan &lt;Test&gt;"));
        drop(xml_entry);
        assert!(archive.by_name("word/media/page_1.jpg").is_ok());

        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }
}
