//! Typed domain error definitions for PindainApp.

use thiserror::Error;

/// Unified application error type across storage, image/PDF pipelines, platform host, and network APIs.
#[derive(Debug, Error)]
pub enum AppError {
    /// File system or I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// SQLite persistence error.
    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    /// JSON serialization or deserialization error.
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Image decoding, transformation, or encoding error.
    #[error("Image processing error: {0}")]
    Image(#[from] image::ImageError),

    /// PDF generation or manipulation error.
    #[error("PDF export error: {0}")]
    Pdf(String),

    /// Local ONNX AI runtime, download, or inference error.
    #[error("AI runtime error: {0}")]
    Ai(String),

    /// HTTP client or network transport error.
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),

    /// Server-side API error with optional custom `x-is-error-code` header.
    #[error("API error (status={status:?}, code={errcode}, xerrcode={xerrcode}): {message}")]
    Api {
        status: Option<u16>,
        errcode: String,
        xerrcode: String,
        message: String,
    },

    /// Unsupported file format or invalid user input.
    #[error("Validation error: {0}")]
    Validation(String),

    /// OS capability or permission not available / denied.
    #[error("Platform capability unavailable: {0}")]
    PlatformUnavailable(String),

    /// Requested record or resource could not be found.
    #[error("Resource not found: {0}")]
    NotFound(String),
}

/// Convenience alias for fallible application results.
pub type AppResult<T> = Result<T, AppError>;
