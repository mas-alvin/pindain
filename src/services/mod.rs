//! Service layer abstractions: platform capabilities, persistence, image/PDF pipelines, and network APIs.

pub mod ai_runtime;
pub mod api_client;
pub mod docx_export;
pub mod image_pipeline;
pub mod pdf_export;
pub mod platform;
pub mod scan_enhance;
pub mod storage;
pub mod workspace_service;

pub use ai_runtime::AiInferenceService;
pub use api_client::{CamScannerProtocolClient, OcrService};
pub use docx_export::{DocxExporter, DocxPageInput};
pub use image_pipeline::{ImageProcessor, PureRustImageProcessor};
pub use pdf_export::{LopdfExporter, PdfExporter};
pub use platform::{create_platform_host, PlatformHost, PlatformKind};
pub use scan_enhance::{ScanEnhanceConfig, ScanPreset};
pub use storage::{generate_device_id, new_folder_id, SqliteStorage, StorageRepository};
pub use workspace_service::AppServices;
