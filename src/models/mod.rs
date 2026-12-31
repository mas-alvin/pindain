//! Domain models, shared enums, error types, and localization tables.

pub mod ai_model;
pub mod document;
pub mod error;
pub mod locale;
pub mod ocr;
pub mod settings;
pub mod shared;
pub mod transfer;

pub use ai_model::{
    AiEngineStatus, AiInferenceReport, AiModelId, AiModelSpec, AiModelStatus, AiPackInstallState,
    OrtRuntimeAsset,
};
pub use document::{
    Document, DocumentId, DocumentPage, FilterPreset, Folder, FolderId, NormalizedPoint, PageId,
    QuadPoints, SelectionRect,
};
pub use error::{AppError, AppResult};
pub use locale::{LocaleId, LocaleStrings};
pub use ocr::{
    DeviceIdentity, OcrParagraphBlock, OcrParagraphResponse, OcrQuotaStatus, OcrTextLine,
};
pub use settings::{ApiEndpointMap, AppSettings};
pub use shared::{
    ApiEnvironment, ClipType, ExportFormat, FolderOp, SortOrder, SupportedImageFormat,
    SystemMsgStatus, TeamPermission, ToastKind, UserTier,
};
pub use transfer::{DownloadItem, DownloadStatus, SavePathDraft};
