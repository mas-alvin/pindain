//! Download and export transfer models matching the target SavePath and Download dialogs.

use serde::{Deserialize, Serialize};

use super::shared::ExportFormat;

/// Lifecycle state of an active export/download job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DownloadStatus {
    #[default]
    Ready,
    Downloading,
    Done,
    Failed,
}

/// Progress item tracked by the Export/Download manager (`downloadList[]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadItem {
    pub down_id: u64,
    pub file_name: String,
    pub total_bytes: u64,
    pub offset_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub target_path: Option<String>,
    pub status: DownloadStatus,
    pub error_message: Option<String>,
}

impl DownloadItem {
    /// Calculates completion percentage `[0.0, 100.0]`, returning `None` when total size is unknown (`0`).
    pub fn progress_percent(&self) -> Option<f64> {
        if self.total_bytes == 0 {
            None
        } else {
            let pct = (self.offset_bytes as f64 / self.total_bytes as f64) * 100.0;
            Some(pct.clamp(0.0, 100.0))
        }
    }

    /// Formats byte quantities matching the UI scale (`KB`, `MB`, `GB`, `TB`).
    pub fn format_bytes(bytes: u64) -> String {
        const KB: f64 = 1024.0;
        const MB: f64 = 1024.0 * 1024.0;
        const GB: f64 = 1024.0 * 1024.0 * 1024.0;
        const TB: f64 = 1024.0 * 1024.0 * 1024.0 * 1024.0;

        let b = bytes as f64;
        if b < MB {
            format!("{:.2}KB", b / KB)
        } else if (b - MB).abs() < 0.5 {
            "1MB".to_string()
        } else if b < GB {
            format!("{:.2}MB", b / MB)
        } else if (b - GB).abs() < 0.5 {
            "1GB".to_string()
        } else if b < TB {
            format!("{:.2}GB", b / GB)
        } else {
            "1TB".to_string()
        }
    }
}

/// Draft state for the Save Path confirmation dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SavePathDraft {
    pub origin_platform: String,
    pub document_id: Option<String>,
    pub file_name: String,
    pub selected_directory: String,
    #[serde(default)]
    pub export_format: ExportFormat,
}
