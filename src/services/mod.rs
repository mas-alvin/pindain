//! Service layer abstractions: platform capabilities, persistence, image/PDF pipelines, and network APIs.

pub mod api_client;
pub mod image_pipeline;
pub mod pdf_export;
pub mod platform;
pub mod storage;

pub use api_client::{CamScannerProtocolClient, OcrService};
pub use image_pipeline::{ImageProcessor, PureRustImageProcessor};
pub use pdf_export::{LopdfExporter, PdfExporter};
pub use platform::{create_platform_host, PlatformHost, PlatformKind};
pub use storage::{SqliteStorage, StorageRepository};
