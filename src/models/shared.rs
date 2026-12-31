//! Clean-room Rust equivalents of shared domain constants observed in the target specification.

use bitflags::bitflags;
use serde::{Deserialize, Serialize};

/// Document and folder sort orderings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum SortOrder {
    /// Creation time descending (default).
    #[default]
    CreateDesc = 0,
    /// Creation time ascending.
    CreateAsc = 1,
    /// Title descending.
    NameDesc = 2,
    /// Title ascending.
    NameAsc = 3,
    /// Last updated time descending.
    UpdateDesc = 4,
    /// Last updated time ascending.
    UpdateAsc = 5,
}

/// Account subscription tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum UserTier {
    #[default]
    Normal = 0,
    Premium = 1,
    Business = 2,
    Prestige = 3,
}

/// Folder manipulation operation kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum FolderOp {
    CreateDir = 1,
    RenameDir = 2,
    RemoveDir = 3,
    MoveToDir = 4,
    CopyToDir = 5,
    MoveDirToDir = 6,
    CopyDirToDir = 7,
}

bitflags! {
    /// Team folder permission bitmask (`1..256`).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub struct TeamPermission: u32 {
        const DIR_MANAGER = 1;
        const UPLOAD = 2;
        const SEE_MINE = 4;
        const SEE_OTHER = 8;
        const DOWNLOAD = 16;
        const ADD = 32;
        const MODIFY = 64;
        const DELETE = 128;
        const AUTH = 256;
    }
}

/// System notification lifecycle states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SystemMsgStatus {
    #[default]
    Unread,
    Read,
    Deleted,
    Confirmed,
    Refused,
}

/// Semantic toast severity styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ToastKind {
    #[default]
    Success,
    Progress,
    Warning,
    Error,
}

/// Origin mode of an OCR capture session (`CLIP_TYPE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum ClipType {
    #[default]
    Screenshot = 1,
    LocalFile = 2,
}

/// Target API environment profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ApiEnvironment {
    #[default]
    OfflineLocal,
    Online,
    Pre,
    Test,
    Dev,
    Custom,
}

/// Image formats accepted for import and scan enhancement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SupportedImageFormat {
    Jpg,
    Jpeg,
    Jfif,
    Png,
    Bmp,
    Gif,
    Webp,
    Svg,
}

impl SupportedImageFormat {
    /// Parses a file extension case-insensitively without leading dot.
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "jpg" => Some(Self::Jpg),
            "jpeg" => Some(Self::Jpeg),
            "jfif" => Some(Self::Jfif),
            "png" => Some(Self::Png),
            "bmp" => Some(Self::Bmp),
            "gif" => Some(Self::Gif),
            "webp" => Some(Self::Webp),
            "svg" => Some(Self::Svg),
            _ => None,
        }
    }

    /// Returns whether the given extension is a valid raster/image import candidate.
    pub fn is_supported_extension(ext: &str) -> bool {
        Self::from_extension(ext).is_some()
    }
}

/// Output format and sizing mode when saving or exporting scanned documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ExportFormat {
    /// Multi-page PDF matching each scanned page's aspect ratio with lightweight JPEG compression.
    #[default]
    PdfMatchPhoto,
    /// Standard A4 multi-page PDF (`595 x 842 pt`) with lightweight JPEG compression.
    PdfA4,
    /// Microsoft Word (`.docx`) embedding clean color scans + recognized editable paragraphs.
    DocxDocument,
    /// Compressed JPEG scan preserving exact cropped paper pixel dimensions.
    ImageJpg,
    /// Lossless PNG scan preserving exact cropped paper pixel dimensions.
    ImagePng,
}

impl ExportFormat {
    /// Canonical lowercase file extension without dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::PdfMatchPhoto | Self::PdfA4 => "pdf",
            Self::DocxDocument => "docx",
            Self::ImageJpg => "jpg",
            Self::ImagePng => "png",
        }
    }

    /// Human-readable option label for save dialogs.
    pub fn label(self) -> &'static str {
        match self {
            Self::PdfMatchPhoto => "PDF (Match Photo Size)",
            Self::PdfA4 => "PDF (A4)",
            Self::DocxDocument => "Word Document (.docx)",
            Self::ImageJpg => "JPG Scan (Photo Size)",
            Self::ImagePng => "PNG Scan (Lossless)",
        }
    }

    /// Rewrites a draft filename suffix cleanly when switching export formats.
    pub fn with_matching_extension(self, file_name: &str) -> String {
        let trimmed = file_name.trim();
        let stem = if trimmed.is_empty() {
            "Pindain_Scan"
        } else {
            let lower = trimmed.to_ascii_lowercase();
            if lower.ends_with(".pdf") || lower.ends_with(".jpg") || lower.ends_with(".png") {
                &trimmed[..trimmed.len() - 4]
            } else if lower.ends_with(".jpeg") || lower.ends_with(".docx") {
                &trimmed[..trimmed.len() - 5]
            } else {
                trimmed
            }
        };
        format!("{stem}.{}", self.extension())
    }
}
