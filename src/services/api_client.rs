//! External HTTP protocol client aligned with `src/core/request` and `src/components/clip/model/clip.js`.

use std::future::Future;
use std::pin::Pin;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use crate::models::{
    ApiEndpointMap, AppError, AppResult, OcrParagraphBlock, OcrParagraphResponse, OcrQuotaStatus,
    OcrTextLine,
};

/// Boxed async future for OCR and quota service calls.
pub type ApiFuture<'a, T> = Pin<Box<dyn Future<Output = AppResult<T>> + Send + 'a>>;

/// Service contract for OCR recognition, device registration, and quota checks.
pub trait OcrService: Send + Sync {
    /// Registers device attribute (`/setUserAttribute` or offline no-op).
    fn register_device(&self, device_id: &str) -> ApiFuture<'_, ()>;

    /// Queries free screenshot/OCR quota (`/queryProperty` or offline unlimited).
    fn query_quota(&self, device_id: &str, token: Option<&str>) -> ApiFuture<'_, OcrQuotaStatus>;

    /// Runs OCR on base64 image payload and returns structured paragraph blocks.
    fn recognize_image_base64(
        &self,
        image_base64: &str,
        device_id: &str,
        token: Option<&str>,
    ) -> ApiFuture<'_, OcrParagraphResponse>;
}

/// Protocol-compliant client supporting both offline-first local mode and configurable remote APIs.
pub struct CamScannerProtocolClient {
    http: reqwest::Client,
    endpoints: ApiEndpointMap,
    offline_mode: bool,
    client_app_tag: String,
}

#[derive(Debug, Deserialize)]
struct CloudOcrEnvelope {
    paragraph_ocr: Option<String>,
    cloud_ocr: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LegacyOcrInner {
    ocr_user_text: Option<String>,
}

impl CamScannerProtocolClient {
    /// Builds a protocol client with `rustls` TLS and configurable endpoint base URLs.
    pub fn new(endpoints: ApiEndpointMap, offline_mode: bool) -> AppResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        Ok(Self {
            http,
            endpoints,
            offline_mode,
            client_app_tag: "web_camscanner@5.19.0".to_string(),
        })
    }

    fn cache_buster_ms() -> u128 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    }

    fn extract_api_error(status: reqwest::StatusCode, xerr: String, body: &str) -> AppError {
        let parsed: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
        let errcode = parsed
            .get("errcode")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let message = parsed
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or(body)
            .to_string();
        AppError::Api {
            status: Some(status.as_u16()),
            errcode,
            xerrcode: xerr,
            message,
        }
    }
}

impl OcrService for CamScannerProtocolClient {
    fn register_device(&self, device_id: &str) -> ApiFuture<'_, ()> {
        let device_id = device_id.to_string();
        Box::pin(async move {
            if self.offline_mode {
                return Ok(());
            }
            let url = format!(
                "{}/setUserAttribute",
                self.endpoints.old_web_api_user.trim_end_matches('/')
            );
            let form = [
                ("attribute", "reg_device"),
                ("client_app", self.client_app_tag.as_str()),
                ("device_id", device_id.as_str()),
                ("value", device_id.as_str()),
            ];
            let resp = self.http.post(url).form(&form).send().await?;
            let status = resp.status();
            let xerr = resp
                .headers()
                .get("x-is-error-code")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            if !status.is_success() {
                let body = resp.text().await.unwrap_or_default();
                return Err(Self::extract_api_error(status, xerr, &body));
            }
            Ok(())
        })
    }

    fn query_quota(&self, device_id: &str, token: Option<&str>) -> ApiFuture<'_, OcrQuotaStatus> {
        let device_id = device_id.to_string();
        let token = token.map(ToOwned::to_owned);
        Box::pin(async move {
            if self.offline_mode {
                return Ok(OcrQuotaStatus {
                    ocr_balance: 999,
                    is_vip: true,
                    vip_expiry_epoch_ms: None,
                    ocr_free: true,
                });
            }
            let url = format!(
                "{}/queryProperty",
                self.endpoints.old_web_api_user.trim_end_matches('/')
            );
            let mut form = vec![
                ("client_app", self.client_app_tag.clone()),
                ("device_id", device_id),
                ("property", "screenshot_count".to_string()),
                ("time_zone", "0".to_string()),
            ];
            if let Some(tok) = token {
                form.push(("token", tok));
            }
            let resp = self.http.post(url).form(&form).send().await?;
            let status = resp.status();
            let xerr = resp
                .headers()
                .get("x-is-error-code")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let body = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(Self::extract_api_error(status, xerr, &body));
            }
            let val: serde_json::Value = serde_json::from_str(&body)?;
            let bal = val
                .pointer("/data/screenshot_balance")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            Ok(OcrQuotaStatus {
                ocr_balance: u32::try_from(bal).unwrap_or(u32::MAX),
                is_vip: false,
                vip_expiry_epoch_ms: None,
                ocr_free: true,
            })
        })
    }

    fn recognize_image_base64(
        &self,
        image_base64: &str,
        device_id: &str,
        token: Option<&str>,
    ) -> ApiFuture<'_, OcrParagraphResponse> {
        let payload = image_base64.to_string();
        let device_id = device_id.to_string();
        let token = token.map(ToOwned::to_owned);
        Box::pin(async move {
            if self.offline_mode {
                return Ok(OcrParagraphResponse {
                    position_detail: vec![OcrParagraphBlock {
                        lines: vec![OcrTextLine {
                            text: format!(
                                "[Local Offline Mode] Image ready ({} base64 chars). Configure an external OCR provider in Settings or inspect extracted local document metadata.",
                                payload.len()
                            ),
                        }],
                    }],
                });
            }
            let base = self.endpoints.oapi.trim_end_matches('/');
            let query = match token {
                Some(tok) if !tok.is_empty() => format!("type=paragraph&token={tok}"),
                _ => format!("type=paragraph&device_id={device_id}"),
            };
            let url = format!("{base}/web/cloud_ocr?{query}&t={}", Self::cache_buster_ms());
            let resp = self
                .http
                .post(url)
                .header(reqwest::header::CONTENT_TYPE, "text/plain;charset=UTF-8")
                .body(payload)
                .send()
                .await?;
            let status = resp.status();
            let xerr = resp
                .headers()
                .get("x-is-error-code")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let body = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(Self::extract_api_error(status, xerr, &body));
            }
            let env: CloudOcrEnvelope = serde_json::from_str(&body)?;
            if let Some(paragraph_json) = env.paragraph_ocr {
                return Ok(serde_json::from_str(&paragraph_json)?);
            }
            if let Some(cloud_json) = env.cloud_ocr {
                let inner: LegacyOcrInner = serde_json::from_str(&cloud_json)?;
                return Ok(OcrParagraphResponse {
                    position_detail: vec![OcrParagraphBlock {
                        lines: vec![OcrTextLine {
                            text: inner.ocr_user_text.unwrap_or_default(),
                        }],
                    }],
                });
            }
            Ok(OcrParagraphResponse::default())
        })
    }
}
