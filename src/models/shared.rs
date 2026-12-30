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
