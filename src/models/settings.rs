//! Application settings and external API endpoint configuration models.

use serde::{Deserialize, Serialize};

use super::locale::LocaleId;
use super::shared::{ApiEnvironment, SortOrder};

/// Configurable API base URLs aligned with `src/config/{online,pre,test,dev}/api.js`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiEndpointMap {
    pub workspace_url: String,
    pub old_web_api_user: String,
    pub oapi: String,
    pub sapi_domestic: String,
    pub sapi_foreign: String,
    pub papi: String,
    pub uapi: String,
    pub api_qr_login: String,
    pub ubd_logger: String,
}

impl ApiEndpointMap {
    /// Returns the endpoint map for the chosen environment profile.
    pub fn for_environment(env: ApiEnvironment) -> Self {
        match env {
            ApiEnvironment::Online | ApiEnvironment::Pre => Self::online(),
            ApiEnvironment::Test | ApiEnvironment::Dev => Self::sandbox(),
            ApiEnvironment::OfflineLocal | ApiEnvironment::Custom => Self::local_default(),
        }
    }

    /// Production endpoint profile observed in `src/config/online/api.js`.
    pub fn online() -> Self {
        Self {
            workspace_url: "https://v4.camscanner.com/file/recent".to_string(),
            old_web_api_user: "https://v3.camscanner.com/api".to_string(),
            oapi: "https://open.camscanner.com/sync/".to_string(),
            sapi_domestic: "https://cs8.intsig.net/sync".to_string(),
            sapi_foreign: "https://d82.intsig.net/sync".to_string(),
            papi: "https://api-cs.intsig.net/purchase/".to_string(),
            uapi: "https://api.intsig.net/user/cs".to_string(),
            api_qr_login: "https://api-cs.intsig.net/user/cs/qr".to_string(),
            ubd_logger: "https://webcs-ubd.intsig.net".to_string(),
        }
    }

    /// Sandbox endpoint profile observed in `src/config/test/api.js`.
    pub fn sandbox() -> Self {
        Self {
            workspace_url: "http://v4-sandbox.camscanner.com".to_string(),
            old_web_api_user: "https://v3-sandbox.camscanner.com/api".to_string(),
            oapi: "https://open-sandbox.camscanner.com/sync/".to_string(),
            sapi_domestic: "https://cs1-sandbox.intsig.net/sync".to_string(),
            sapi_foreign: "https://cs2-sandbox.intsig.net/sync".to_string(),
            papi: "https://api-cs-sandbox.intsig.net/purchase/".to_string(),
            uapi: "https://api-sandbox.intsig.net/user/cs".to_string(),
            api_qr_login: "https://api-cs-sandbox.intsig.net/user/cs/qr".to_string(),
            ubd_logger: "https://webcs-ubd-sandbox.intsig.net".to_string(),
        }
    }

    /// Local-first endpoint profile used when running standalone without external sync.
    pub fn local_default() -> Self {
        Self {
            workspace_url: "http://127.0.0.1:0".to_string(),
            old_web_api_user: "http://127.0.0.1:0/api".to_string(),
            oapi: "http://127.0.0.1:0/sync/".to_string(),
            sapi_domestic: "http://127.0.0.1:0/sync".to_string(),
            sapi_foreign: "http://127.0.0.1:0/sync".to_string(),
            papi: "http://127.0.0.1:0/purchase/".to_string(),
            uapi: "http://127.0.0.1:0/user/cs".to_string(),
            api_qr_login: "http://127.0.0.1:0/user/cs/qr".to_string(),
            ubd_logger: "http://127.0.0.1:0/ubd".to_string(),
        }
    }
}

/// Persisted application preferences replacing `electron-store` keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    pub save_path: String,
    pub locale: LocaleId,
    pub device_id: String,
    pub token: Option<String>,
    pub is_domestic: bool,
    pub ocr_balance: u32,
    pub auth_status: bool,
    pub sort_order: SortOrder,
    pub api_env: ApiEnvironment,
    pub endpoints: ApiEndpointMap,
    pub offline_mode: bool,
    /// When true and Core AI is installed, newly imported scans default to `AiMagicPro`.
    #[serde(default)]
    pub ai_prefer_default: bool,
    /// Apply optional `UVDoc` curved-page unwarping when installed.
    #[serde(default = "default_true")]
    pub ai_enable_unwarp: bool,
    /// Apply optional `DocShadow` shadow removal when installed.
    #[serde(default = "default_true")]
    pub ai_enable_shadow_ai: bool,
    /// Apply optional `NAFNet` deblurring when installed.
    #[serde(default)]
    pub ai_enable_deblur: bool,
    /// Intra-op CPU thread budget for ONNX inference (`0` = automatic `min(cores, 4)`).
    #[serde(default)]
    pub ai_threads: u8,
}

fn default_true() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            save_path: String::new(),
            locale: LocaleId::EnUs,
            device_id: String::new(),
            token: None,
            is_domestic: false,
            ocr_balance: 0,
            auth_status: true,
            sort_order: SortOrder::CreateDesc,
            api_env: ApiEnvironment::OfflineLocal,
            endpoints: ApiEndpointMap::local_default(),
            offline_mode: true,
            ai_prefer_default: false,
            ai_enable_unwarp: true,
            ai_enable_shadow_ai: true,
            ai_enable_deblur: false,
            ai_threads: 0,
        }
    }
}
