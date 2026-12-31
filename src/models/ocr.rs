//! OCR result structures, quota status, and device identity models.

use serde::{Deserialize, Serialize};

/// Single recognized text line within an OCR paragraph block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct OcrTextLine {
    pub text: String,
}

/// Paragraph block returned by OCR services (`position_detail[]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct OcrParagraphBlock {
    #[serde(default)]
    pub lines: Vec<OcrTextLine>,
}

/// Structured paragraph OCR response (`cloud_ocr` / `paragraph_ocr`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct OcrParagraphResponse {
    #[serde(default)]
    pub position_detail: Vec<OcrParagraphBlock>,
}

impl OcrParagraphResponse {
    /// Joins paragraph blocks into newline-separated plain text with blank lines between paragraphs.
    pub fn to_plain_text(&self) -> String {
        self.position_detail
            .iter()
            .map(|block| {
                block
                    .lines
                    .iter()
                    .map(|line| line.text.trim_end())
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

/// Device and subscription OCR quota state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct OcrQuotaStatus {
    pub ocr_balance: u32,
    pub is_vip: bool,
    pub vip_expiry_epoch_ms: Option<i64>,
    pub ocr_free: bool,
}

/// Deterministic client device identity (`PC_<uuid>_<store>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceIdentity {
    pub device_id: String,
    pub platform_tag: String,
}
