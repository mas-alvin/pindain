//! Domain specifications for offline ONNX document AI models and runtime binaries.

use serde::{Deserialize, Serialize};

/// Identifiers for supported open-source local document ONNX models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AiModelId {
    /// Lightweight core text super-resolution & anti-JPEG cleanup (`2x-spanx2-ch48.onnx`, ~1.6 MB).
    Span2xText,
    /// Optional curved document geometric unwarping (`PaddlePaddle/UVDoc_onnx`, ~30.2 MB).
    UvDocUnwarp,
    /// Optional Retinex shadow illumination estimator (`docshadow_sd7k.onnx`, ~114.5 MB).
    DocShadowSd7k,
    /// Optional motion/focus deblurring (`deblurring_nafnet_2025may.onnx`, ~87.5 MB).
    NafNetDeblur,
}

impl AiModelId {
    /// All registered ONNX models in recommended install order.
    pub const ALL: &'static [Self] = &[
        Self::Span2xText,
        Self::UvDocUnwarp,
        Self::DocShadowSd7k,
        Self::NafNetDeblur,
    ];

    /// Stable identifier string for UI callbacks and persistence.
    pub fn id_str(self) -> &'static str {
        match self {
            Self::Span2xText => "span_2x_text",
            Self::UvDocUnwarp => "uvdoc_unwarp",
            Self::DocShadowSd7k => "docshadow_sd7k",
            Self::NafNetDeblur => "nafnet_deblur",
        }
    }

    /// Parses an `AiModelId` from its stable string identifier.
    pub fn from_id_str(raw: &str) -> Option<Self> {
        match raw.trim() {
            "span_2x_text" => Some(Self::Span2xText),
            "uvdoc_unwarp" => Some(Self::UvDocUnwarp),
            "docshadow_sd7k" => Some(Self::DocShadowSd7k),
            "nafnet_deblur" => Some(Self::NafNetDeblur),
            _ => None,
        }
    }

    /// Returns static verified metadata, download URL, and SHA-256 digest for this model.
    pub fn spec(self) -> AiModelSpec {
        match self {
            Self::Span2xText => AiModelSpec {
                id: self,
                title: "SPAN 2x Text Sharpen (Core)",
                subtitle: "Lightweight 2x neural text upscaler & anti-JPEG cleanup for crisp handwriting and small fonts.",
                file_name: "2x-spanx2-ch48.onnx",
                url: "https://huggingface.co/notaneimu/onnx-image-models/resolve/main/2x-spanx2-ch48.onnx",
                size_bytes: 1_659_067,
                sha256: "7856a5386629b8e46cbf8a75b3446ed1ba20338c91d92d2ec961b0414b8d2d3a",
                license: "Apache-2.0",
                is_core: true,
            },
            Self::UvDocUnwarp => AiModelSpec {
                id: self,
                title: "UVDoc Page Unwarp (Optional)",
                subtitle: "Predicts a 2D unwarping coordinate grid to flatten curved book pages and wavy sheets.",
                file_name: "uvdoc_unwarp.onnx",
                url: "https://huggingface.co/PaddlePaddle/UVDoc_onnx/resolve/main/inference.onnx",
                size_bytes: 31_684_150,
                sha256: "54cab30dc2cf347b4f3d6971c833b1c3d84f5ef17280f1f6d15796bff20e63d6",
                license: "Apache-2.0",
                is_core: false,
            },
            Self::DocShadowSd7k => AiModelSpec {
                id: self,
                title: "DocShadow Illumination (Optional)",
                subtitle: "Estimates low-res illumination gain maps to clean harsh shadows before crisp thresholding.",
                file_name: "docshadow_sd7k.onnx",
                url: "https://huggingface.co/T8RIN/imagetoolbox-models/resolve/main/scans/docshadow_sd7k.onnx",
                size_bytes: 120_041_674,
                sha256: "8c09b9320a0fb3c53806cdf9cb8410b3706c77caed81f4ec1cb0bf2cbd14b049",
                license: "Upstream SD7K Research Weights",
                is_core: false,
            },
            Self::NafNetDeblur => AiModelSpec {
                id: self,
                title: "NAFNet Motion Deblur (Optional)",
                subtitle: "Recovers out-of-focus or hand-shake camera blur cleanly inside 512px overlapping tiles.",
                file_name: "deblurring_nafnet_2025may.onnx",
                url: "https://huggingface.co/opencv/deblurring_nafnet/resolve/main/deblurring_nafnet_2025may.onnx",
                size_bytes: 91_736_251,
                sha256: "07263f416febecce10193dd648e950b22e397cf521eedab1a114ef77b2bc9587",
                license: "MIT",
                is_core: false,
            },
        }
    }
}

/// Static verified metadata for a downloadable ONNX model pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiModelSpec {
    pub id: AiModelId,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub file_name: &'static str,
    pub url: &'static str,
    pub size_bytes: u64,
    pub sha256: &'static str,
    pub license: &'static str,
    pub is_core: bool,
}

/// Platform-specific dynamic ONNX Runtime library download metadata (`v1.31.0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrtRuntimeAsset {
    pub platform_tag: &'static str,
    pub archive_name: &'static str,
    pub library_file_name: &'static str,
    pub url: &'static str,
    pub expected_bytes: u64,
    pub expected_sha256: Option<&'static str>,
}

impl OrtRuntimeAsset {
    /// Returns the verified ONNX Runtime `v1.31.0` download asset for the current OS/arch.
    pub fn current_platform() -> Option<Self> {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            Some(Self {
                platform_tag: "linux-x86_64",
                archive_name: "onnxruntime-linux-x64-1.31.0.tgz",
                library_file_name: "libonnxruntime.so",
                url: "https://github.com/microsoft/onnxruntime/releases/download/v1.31.0/onnxruntime-linux-x64-1.31.0.tgz",
                expected_bytes: 11_408_003,
                expected_sha256: Some("cc5c72baf5ae5c8238a6841f0897227be2d02826b9cf98eaf02fdefaeeb03a57"),
            })
        }
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        {
            Some(Self {
                platform_tag: "linux-aarch64",
                archive_name: "onnxruntime-linux-aarch64-1.31.0.tgz",
                library_file_name: "libonnxruntime.so",
                url: "https://github.com/microsoft/onnxruntime/releases/download/v1.31.0/onnxruntime-linux-aarch64-1.31.0.tgz",
                expected_bytes: 10_331_104,
                expected_sha256: Some("c5b8b3cca31f3d643a3b313b8f42e2d0f16a4fcefd02cda343d97bd5306afaab"),
            })
        }
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        {
            Some(Self {
                platform_tag: "windows-x86_64",
                archive_name: "onnxruntime-win-x64-1.31.0.zip",
                library_file_name: "onnxruntime.dll",
                url: "https://github.com/microsoft/onnxruntime/releases/download/v1.31.0/onnxruntime-win-x64-1.31.0.zip",
                expected_bytes: 82_887_349,
                expected_sha256: Some("3958d8a44984160692c1b4ffd0de3cb48f8c39f9d34bb31e433db06e30b82195"),
            })
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            Some(Self {
                platform_tag: "macos-arm64",
                archive_name: "onnxruntime-osx-arm64-1.31.0.tgz",
                library_file_name: "libonnxruntime.dylib",
                url: "https://github.com/microsoft/onnxruntime/releases/download/v1.31.0/onnxruntime-osx-arm64-1.31.0.tgz",
                expected_bytes: 36_549_009,
                expected_sha256: Some("1031b36dd3bdaa8d976a6130d9cf2a05e9be320b93ae804f8427b91dc3432afc"),
            })
        }
        #[cfg(all(target_os = "android", target_arch = "aarch64"))]
        {
            Some(Self {
                platform_tag: "android-arm64-v8a",
                archive_name: "onnxruntime-android-1.31.0.aar",
                library_file_name: "libonnxruntime.so",
                url: "https://repo1.maven.org/maven2/com/microsoft/onnxruntime/onnxruntime-android/1.31.0/onnxruntime-android-1.31.0.aar",
                expected_bytes: 55_138_854,
                expected_sha256: None,
            })
        }
        #[cfg(not(any(
            all(target_os = "linux", target_arch = "x86_64"),
            all(target_os = "linux", target_arch = "aarch64"),
            all(target_os = "windows", target_arch = "x86_64"),
            all(target_os = "macos", target_arch = "aarch64"),
            all(target_os = "android", target_arch = "aarch64")
        )))]
        {
            None
        }
    }
}

/// Installation state for a single local ONNX model or runtime library.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AiPackInstallState {
    #[default]
    NotInstalled,
    Downloading { progress_pct: u8 },
    InstalledVerified,
    VerificationFailed,
}

/// Status snapshot of an individual registered ONNX model pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiModelStatus {
    pub id: AiModelId,
    pub state: AiPackInstallState,
    pub installed_bytes: u64,
    pub local_path: String,
}

/// Complete status snapshot of the offline ONNX AI subsystem exposed to Settings and Studio UI.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AiEngineStatus {
    pub runtime_installed: bool,
    pub runtime_downloading: bool,
    pub runtime_path: Option<String>,
    pub runtime_source: String,
    pub models_dir: String,
    pub core_ready: bool,
    pub models: Vec<AiModelStatus>,
    pub active_download_label: Option<String>,
    pub last_error: Option<String>,
}

impl AiEngineStatus {
    /// Returns true when both the dynamic ORT runtime library and `Span2xText` core model are installed.
    pub fn is_magic_pro_ready(&self) -> bool {
        self.runtime_installed && self.core_ready
    }

    /// Looks up the install state of a specific model.
    pub fn model_state(&self, id: AiModelId) -> AiPackInstallState {
        self.models
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.state.clone())
            .unwrap_or(AiPackInstallState::NotInstalled)
    }
}

/// Summary telemetry emitted by `AiInferenceService` when enhancing a page with `AiMagicPro`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AiInferenceReport {
    pub ai_applied: bool,
    pub used_models: Vec<AiModelId>,
    pub fallback_reason: Option<String>,
    pub elapsed_ms: u64,
}
