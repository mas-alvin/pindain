//! Core document, page, folder, and crop-selection models.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Strongly-typed document identifier (UUID v4 string).
pub type DocumentId = String;
/// Strongly-typed page identifier (UUID v4 string).
pub type PageId = String;
/// Strongly-typed folder identifier (`"root"` or UUID v4 string).
pub type FolderId = String;

/// Reserved root folder identifier matching the target specification (`dirRoot = "root"`).
pub const ROOT_FOLDER_ID: &str = "root";

/// Image enhancement filter modes for scanned pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum FilterPreset {
    #[default]
    Original,
    CamScannerCrisp,
    AutoEnhance,
    MagicColor,
    Grayscale,
    BlackAndWhite,
    /// Offline local ONNX AI enhancement (`SPAN 2x` + optional `UVDoc`/`DocShadow` + crisp ink polish).
    AiMagicPro,
}

impl FilterPreset {
    /// Stable string tag stored in SQLite.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::CamScannerCrisp => "camscanner_crisp",
            Self::AutoEnhance => "auto_enhance",
            Self::MagicColor => "magic_color",
            Self::Grayscale => "grayscale",
            Self::BlackAndWhite => "black_and_white",
            Self::AiMagicPro => "ai_magic_pro",
        }
    }

    /// Parses a persisted string tag safely.
    pub fn from_str_lossy(value: &str) -> Self {
        match value {
            "camscanner_crisp" => Self::CamScannerCrisp,
            "auto_enhance" => Self::AutoEnhance,
            "magic_color" => Self::MagicColor,
            "grayscale" => Self::Grayscale,
            "black_and_white" => Self::BlackAndWhite,
            "ai_magic_pro" => Self::AiMagicPro,
            _ => Self::Original,
        }
    }
}

/// Normalized `[0.0, 1.0]` point for perspective crop vertices.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalizedPoint {
    pub x: f32,
    pub y: f32,
}

/// Four-corner perspective crop quad (`top_left`, `top_right`, `bottom_right`, `bottom_left`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct QuadPoints {
    pub top_left: NormalizedPoint,
    pub top_right: NormalizedPoint,
    pub bottom_right: NormalizedPoint,
    pub bottom_left: NormalizedPoint,
}

impl Default for QuadPoints {
    fn default() -> Self {
        Self {
            top_left: NormalizedPoint { x: 0.0, y: 0.0 },
            top_right: NormalizedPoint { x: 1.0, y: 0.0 },
            bottom_right: NormalizedPoint { x: 1.0, y: 1.0 },
            bottom_left: NormalizedPoint { x: 0.0, y: 1.0 },
        }
    }
}

/// Interactive rectangular screen/image capture selection (`selectRectMeta`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SelectionRect {
    pub x: f64,
    pub y: f64,
    pub start_x: f64,
    pub start_y: f64,
    pub width: f64,
    pub height: f64,
    pub drawing: bool,
    pub dragging: bool,
}

impl SelectionRect {
    /// Minimum selection threshold in pixels (`w > 3 && h > 3`).
    pub fn is_valid_selection(&self) -> bool {
        self.width > 3.0 && self.height > 3.0
    }

    /// Computes normalized coordinates from drag start to current cursor position.
    pub fn update_drag(&mut self, current_x: f64, current_y: f64) {
        let delta_w = current_x - self.start_x;
        let delta_h = current_y - self.start_y;
        self.x = if delta_w >= 0.0 {
            self.start_x
        } else {
            current_x
        };
        self.y = if delta_h >= 0.0 {
            self.start_y
        } else {
            current_y
        };
        self.width = delta_w.abs();
        self.height = delta_h.abs();
    }
}

/// Hierarchical folder container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: FolderId,
    pub parent_id: Option<FolderId>,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Single scanned or imported page belonging to a document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentPage {
    pub id: PageId,
    pub document_id: DocumentId,
    pub order_index: u32,
    pub source_path: String,
    pub processed_path: Option<String>,
    pub filter_mode: FilterPreset,
    pub rotation_deg: u16,
    pub crop_quad: QuadPoints,
    pub ocr_text: String,
}

/// Document record in the workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub id: DocumentId,
    pub folder_id: FolderId,
    pub title: String,
    pub tags: Vec<String>,
    pub page_count: u32,
    pub thumbnail_path: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
