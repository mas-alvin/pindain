//! Unified service coordinator wiring Storage, ImageProcessor, PdfExporter, OcrService, and PlatformHost.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::Utc;

use crate::models::document::ROOT_FOLDER_ID;
use crate::models::{
    AiInferenceReport, AppError, AppResult, AppSettings, ClipType, Document, DocumentPage,
    ExportFormat, FilterPreset, Folder, OcrParagraphBlock, OcrParagraphResponse, OcrTextLine,
    QuadPoints, SelectionRect, SortOrder,
};
use crate::services::ai_runtime::AiInferenceService;
use crate::services::api_client::{CamScannerProtocolClient, OcrService};
use crate::services::docx_export::{DocxExporter, DocxPageInput};
use crate::services::image_pipeline::{ImageProcessor, PureRustImageProcessor};
use crate::services::pdf_export::{LopdfExporter, PdfExporter};
use crate::services::platform::{create_platform_host, PlatformHost};
use crate::services::storage::{generate_device_id, new_folder_id, SqliteStorage, StorageRepository};
use crate::state::{AppState, ViewportMode};

/// Shared runtime services held in Dioxus root context.
#[derive(Clone)]
pub struct AppServices {
    pub data_dir: PathBuf,
    pub host: Arc<dyn PlatformHost>,
    pub storage: Arc<SqliteStorage>,
    pub processor: Arc<PureRustImageProcessor>,
    pub exporter: Arc<LopdfExporter>,
    pub ai_runtime: Arc<AiInferenceService>,
}

impl AppServices {
    /// Initializes persistent storage under the OS application data directory and hydrates `AppState`.
    pub fn bootstrap() -> AppResult<(Self, AppState)> {
        let host: Arc<dyn PlatformHost> = Arc::from(create_platform_host());
        let data_dir = host.app_data_dir()?;
        Self::bootstrap_with_host_and_dir(host, data_dir)
    }

    /// Initializes services using an explicit host and data directory (also used by integration tests).
    pub fn bootstrap_with_host_and_dir(
        host: Arc<dyn PlatformHost>,
        data_dir: PathBuf,
    ) -> AppResult<(Self, AppState)> {
        std::fs::create_dir_all(data_dir.join("pages"))?;
        std::fs::create_dir_all(data_dir.join("thumbs"))?;

        let storage = Arc::new(SqliteStorage::open(&data_dir)?);
        let mut settings = storage.load_settings()?;

        if !storage.has_saved_settings() {
            settings.locale = host.system_locale();
            settings.device_id = generate_device_id(host.kind().store_tag());
            settings.save_path = host
                .default_export_dir()?
                .to_string_lossy()
                .into_owned();
            settings.auth_status = host.has_capture_permission();
            storage.save_settings(&settings)?;
        } else if settings.device_id.is_empty() {
            settings.device_id = generate_device_id(host.kind().store_tag());
            storage.save_settings(&settings)?;
        }

        let ai_runtime = Arc::new(AiInferenceService::new(&data_dir));
        let services = Self {
            data_dir,
            host: host.clone(),
            storage: storage.clone(),
            processor: Arc::new(PureRustImageProcessor),
            exporter: Arc::new(LopdfExporter),
            ai_runtime,
        };

        let state = services.build_initial_state(settings)?;
        Ok((services, state))
    }

    fn build_initial_state(&self, settings: AppSettings) -> AppResult<AppState> {
        let folders = self.storage.list_folders()?;
        let documents = self.storage.list_documents(None, settings.sort_order)?;
        let downloads = self.storage.list_export_jobs()?;
        let selected_document_id = documents.first().map(|d| d.id.clone());
        let active_pages = match &selected_document_id {
            Some(id) => self.storage.list_pages(id)?,
            None => Vec::new(),
        };

        let mut state = AppState {
            viewport: if self.host.kind().is_mobile() {
                ViewportMode::Mobile
            } else {
                ViewportMode::Expanded1280
            },
            settings,
            ai_status: self.ai_runtime.engine_status(),
            folders,
            documents,
            selected_document_id,
            active_pages,
            downloads,
            ..AppState::default()
        };
        state.quota.ocr_balance = if state.settings.offline_mode {
            999
        } else {
            state.settings.ocr_balance
        };
        state.quota.is_vip = state.settings.offline_mode;
        state.quota.ocr_free = state.settings.offline_mode;
        Ok(state)
    }

    /// Creates a new folder in SQLite and returns the updated folder list.
    pub fn create_folder(&self, name: &str) -> AppResult<Vec<Folder>> {
        let now = Utc::now();
        let folder = Folder {
            id: new_folder_id(),
            parent_id: Some(ROOT_FOLDER_ID.to_string()),
            name: name.to_string(),
            created_at: now,
            updated_at: now,
        };
        self.storage.create_folder(&folder)?;
        self.storage.list_folders()
    }

    /// Imports an image file from disk with single-decode in-memory scan processing (zero redundant PNG loops).
    pub fn import_image_file(
        &self,
        path: &Path,
        folder_id: &str,
    ) -> AppResult<(Document, DocumentPage, Vec<u8>)> {
        let decoded = self.processor.decode_validated_image(path)?;
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported_Scan")
            .to_string();
        let orig_png = PureRustImageProcessor::encode_png(&decoded)?;
        self.import_decoded_with_orig_bytes(
            &title,
            &decoded,
            &orig_png,
            folder_id,
            ClipType::LocalFile,
        )
    }

    /// Persists scan bytes as a new Document + Page + thumbnail on disk and in SQLite.
    /// Uploaded local paper photos automatically run 4-corner paper detection, perspective warp,
    /// and `MagicColor` illumination cleanup while retaining `_orig.png` for non-destructive edits.
    pub fn import_png_bytes(
        &self,
        title: &str,
        png_bytes: &[u8],
        folder_id: &str,
        clip_type: ClipType,
    ) -> AppResult<(Document, DocumentPage, Vec<u8>)> {
        let decoded = image::load_from_memory(png_bytes)?;
        self.import_decoded_with_orig_bytes(title, &decoded, png_bytes, folder_id, clip_type)
    }

    fn import_decoded_with_orig_bytes(
        &self,
        title: &str,
        decoded: &image::DynamicImage,
        orig_bytes: &[u8],
        folder_id: &str,
        clip_type: ClipType,
    ) -> AppResult<(Document, DocumentPage, Vec<u8>)> {
        let now = Utc::now();
        let doc_id = uuid::Uuid::new_v4().to_string();
        let page_id = uuid::Uuid::new_v4().to_string();

        let (crop_quad, filter_mode, processed_bytes, display_bytes, thumb_source) =
            if clip_type == ClipType::LocalFile {
                let detected = self
                    .processor
                    .detect_quad_from_image(decoded)
                    .unwrap_or_default();
                let current_settings = self.storage.load_settings().unwrap_or_default();
                let use_ai_default = current_settings.ai_prefer_default
                    && self.ai_runtime.engine_status().is_magic_pro_ready();
                let (preset, cleaned_img) = if use_ai_default {
                    let warped_rgb = self.processor.prepare_warped_rotated_rgb(
                        decoded,
                        0,
                        &detected,
                    )?;
                    let (ai_img, _) = self.ai_runtime.enhance_magic_pro(warped_rgb, &current_settings);
                    (FilterPreset::AiMagicPro, ai_img)
                } else {
                    let preset = FilterPreset::MagicColor;
                    let img = self.processor.enhance_dynamic_image_with_quad(
                        decoded,
                        0,
                        &detected,
                        preset,
                    )?;
                    (preset, img)
                };
                let cleaned_bytes = PureRustImageProcessor::encode_png(&cleaned_img)?;
                (
                    detected,
                    preset,
                    Some(cleaned_bytes.clone()),
                    cleaned_bytes,
                    Some(cleaned_img),
                )
            } else {
                (
                    QuadPoints::default(),
                    FilterPreset::Original,
                    None,
                    orig_bytes.to_vec(),
                    None,
                )
            };

        let thumb_img = thumb_source
            .as_ref()
            .unwrap_or(decoded)
            .thumbnail(240, 240);
        let thumb_bytes = PureRustImageProcessor::encode_png(&thumb_img)?;

        // Write files only after full in-memory enhancement completes so failed imports leave no orphan artifacts.
        let orig_path = self.data_dir.join("pages").join(format!("{page_id}_orig.png"));
        std::fs::write(&orig_path, orig_bytes)?;

        let processed_path = if let Some(ref cleaned_bytes) = processed_bytes {
            let proc_path = self.data_dir.join("pages").join(format!("{page_id}_proc.png"));
            std::fs::write(&proc_path, cleaned_bytes)?;
            Some(proc_path.to_string_lossy().into_owned())
        } else {
            None
        };

        let thumb_path = self.data_dir.join("thumbs").join(format!("{doc_id}.png"));
        std::fs::write(&thumb_path, thumb_bytes)?;

        let target_folder = if folder_id.is_empty() {
            ROOT_FOLDER_ID.to_string()
        } else {
            folder_id.to_string()
        };

        let doc = Document {
            id: doc_id.clone(),
            folder_id: target_folder,
            title: title.to_string(),
            tags: vec!["Scan".to_string()],
            page_count: 1,
            thumbnail_path: Some(thumb_path.to_string_lossy().into_owned()),
            created_at: now,
            updated_at: now,
        };
        self.storage.upsert_document(&doc)?;

        let page = DocumentPage {
            id: page_id,
            document_id: doc_id,
            order_index: 0,
            source_path: orig_path.to_string_lossy().into_owned(),
            processed_path,
            filter_mode,
            rotation_deg: 0,
            crop_quad,
            ocr_text: String::new(),
        };
        self.storage.upsert_page(&page)?;

        Ok((doc, page, display_bytes))
    }

    /// Crops PNG bytes using `SelectionRect` and persists a new scanned document.
    pub fn import_cropped_capture(
        &self,
        source_png: &[u8],
        rect: &SelectionRect,
        folder_id: &str,
    ) -> AppResult<(Document, DocumentPage, Vec<u8>)> {
        let cropped = self.processor.crop_rect(source_png, rect)?;
        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let title = format!("Capture_{stamp}");
        self.import_png_bytes(&title, &cropped, folder_id, ClipType::Screenshot)
    }

    /// Loads the active image bytes (processed if available, else original) for a page.
    pub fn read_page_bytes(&self, page: &DocumentPage) -> AppResult<Vec<u8>> {
        if let Some(ref proc_path) = page.processed_path {
            let p = Path::new(proc_path);
            if p.exists() {
                return Ok(std::fs::read(p)?);
            }
        }
        Ok(std::fs::read(&page.source_path)?)
    }

    /// Loads the untouched original uploaded photo bytes for crop quad adjustment.
    pub fn read_original_page_bytes(&self, page: &DocumentPage) -> AppResult<Vec<u8>> {
        Ok(std::fs::read(&page.source_path)?)
    }

    /// Re-processes a page from its original image using existing `crop_quad`, `rotation_deg`, and `filter`.
    pub fn apply_page_transform(
        &self,
        page: &mut DocumentPage,
        rotation_deg: u16,
        filter: FilterPreset,
    ) -> AppResult<Vec<u8>> {
        let quad = page.crop_quad;
        self.apply_page_transform_with_quad(page, rotation_deg, quad, filter)
    }

    /// Re-processes a page from `_orig.png` using explicit 4-corner `crop_quad`, `rotation_deg`, and `filter`.
    pub fn apply_page_transform_with_quad(
        &self,
        page: &mut DocumentPage,
        rotation_deg: u16,
        crop_quad: QuadPoints,
        filter: FilterPreset,
    ) -> AppResult<Vec<u8>> {
        let settings = self.storage.load_settings().unwrap_or_default();
        let (bytes, _) = self.apply_page_transform_with_settings(
            page,
            rotation_deg,
            crop_quad,
            filter,
            &settings,
        )?;
        Ok(bytes)
    }

    /// Re-processes a page from `_orig.png` using explicit settings (dispatches `AiMagicPro` to local ONNX).
    pub fn apply_page_transform_with_settings(
        &self,
        page: &mut DocumentPage,
        rotation_deg: u16,
        crop_quad: QuadPoints,
        filter: FilterPreset,
        settings: &AppSettings,
    ) -> AppResult<(Vec<u8>, Option<AiInferenceReport>)> {
        let orig_bytes = std::fs::read(&page.source_path)?;
        let (transformed, ai_report) = if filter == FilterPreset::AiMagicPro {
            let decoded = image::load_from_memory(&orig_bytes)?;
            let warped_rgb =
                self.processor
                    .prepare_warped_rotated_rgb(&decoded, rotation_deg, &crop_quad)?;
            let (enhanced, report) = self.ai_runtime.enhance_magic_pro(warped_rgb, settings);
            (PureRustImageProcessor::encode_png(&enhanced)?, Some(report))
        } else {
            (
                self.processor
                    .enhance_page_with_quad(&orig_bytes, rotation_deg, &crop_quad, filter)?,
                None,
            )
        };
        let proc_path = self
            .data_dir
            .join("pages")
            .join(format!("{}_proc.png", page.id));
        std::fs::write(&proc_path, &transformed)?;
        page.rotation_deg = rotation_deg % 360;
        page.crop_quad = crop_quad;
        page.filter_mode = filter;
        page.processed_path = Some(proc_path.to_string_lossy().into_owned());
        self.storage.upsert_page(page)?;

        if page.order_index == 0
            && let Ok(thumb) = self.processor.make_thumbnail_png(&transformed, 240)
        {
            let thumb_path = self
                .data_dir
                .join("thumbs")
                .join(format!("{}.png", page.document_id));
            let _ = std::fs::write(thumb_path, thumb);
        }
        Ok((transformed, ai_report))
    }

    /// Executes OCR via online API, offline PaddleOCR ONNX (`OcrDetV3` + `OcrRecLatin`), or local `tesseract` CLI.
    pub async fn run_ocr(
        &self,
        png_bytes: &[u8],
        settings: &AppSettings,
    ) -> AppResult<OcrParagraphResponse> {
        if !settings.offline_mode {
            let client = CamScannerProtocolClient::new(settings.endpoints.clone(), false)?;
            let b64 = self.processor.encode_base64(png_bytes);
            return client
                .recognize_image_base64(
                    &b64,
                    &settings.device_id,
                    settings.token.as_deref(),
                )
                .await;
        }

        if self.ai_runtime.engine_status().is_offline_ocr_ready() {
            let ai = self.ai_runtime.clone();
            let bytes = png_bytes.to_vec();
            let cfg = settings.clone();
            if let Ok(Ok(resp)) = tokio::task::spawn_blocking(move || -> AppResult<OcrParagraphResponse> {
                let decoded = image::load_from_memory(&bytes)?;
                ai.run_offline_paddle_ocr(&decoded, &cfg)
            })
            .await
            {
                return Ok(resp);
            }
        }

        // Fallback local CLI: check `tesseract` if installed on host.
        if let Some(text) = Self::try_local_tesseract(png_bytes) {
            let blocks = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(|line| OcrParagraphBlock {
                    lines: vec![OcrTextLine {
                        text: line.to_string(),
                    }],
                })
                .collect::<Vec<_>>();
            if !blocks.is_empty() {
                return Ok(OcrParagraphResponse {
                    position_detail: blocks,
                });
            }
        }

        Ok(OcrParagraphResponse {
            position_detail: Vec::new(),
        })
    }

    fn try_local_tesseract(png_bytes: &[u8]) -> Option<String> {
        let tmp_in = std::env::temp_dir().join(format!("pindain_ocr_{}.png", uuid::Uuid::new_v4()));
        if std::fs::write(&tmp_in, png_bytes).is_err() {
            return None;
        }
        let out = std::process::Command::new("tesseract")
            .arg(&tmp_in)
            .arg("stdout")
            .args(["-l", "ind+eng"])
            .output()
            .ok()
            .filter(|res| res.status.success())
            .or_else(|| {
                std::process::Command::new("tesseract")
                    .arg(&tmp_in)
                    .arg("stdout")
                    .output()
                    .ok()
            });
        let _ = std::fs::remove_file(&tmp_in);
        match out {
            Some(res) if res.status.success() => {
                Some(String::from_utf8_lossy(&res.stdout).into_owned())
            }
            _ => None,
        }
    }

    /// Exports all pages of `document_id` into PDF (photo-matched or A4) or lightweight JPG/PNG scan files.
    pub fn export_document(
        &self,
        document_id: &str,
        target_dir: &Path,
        file_name: &str,
        format: ExportFormat,
    ) -> AppResult<(PathBuf, u64)> {
        let pages = self.storage.list_pages(document_id)?;
        if pages.is_empty() {
            return Err(AppError::Validation(
                "Selected document has no pages to export".into(),
            ));
        }
        let mut page_images = Vec::with_capacity(pages.len());
        for page in &pages {
            page_images.push(self.read_page_bytes(page)?);
        }

        std::fs::create_dir_all(target_dir)?;
        let normalized_name = format.with_matching_extension(file_name);
        let out_path = target_dir.join(&normalized_name);

        match format {
            ExportFormat::PdfMatchPhoto => {
                let bytes = self
                    .exporter
                    .export_images_to_pdf_with_mode(&page_images, &out_path, true)?;
                Ok((out_path, bytes))
            }
            ExportFormat::PdfA4 => {
                let bytes = self
                    .exporter
                    .export_images_to_pdf_with_mode(&page_images, &out_path, false)?;
                Ok((out_path, bytes))
            }
            ExportFormat::DocxDocument => {
                let title = self
                    .storage
                    .list_documents(None, SortOrder::CreateDesc)?
                    .into_iter()
                    .find(|d| d.id == document_id)
                    .map(|d| d.title)
                    .unwrap_or_else(|| "Pindain_Document".to_string());
                let docx_pages: Vec<DocxPageInput> = pages
                    .iter()
                    .zip(page_images)
                    .map(|(page, bytes)| DocxPageInput {
                        image_bytes: bytes,
                        ocr_text: page.ocr_text.clone(),
                    })
                    .collect();
                let bytes = DocxExporter.export_pages_to_docx(&title, &docx_pages, &out_path)?;
                Ok((out_path, bytes))
            }
            ExportFormat::ImageJpg | ExportFormat::ImagePng => {
                let total_written = if page_images.len() == 1 {
                    let payload = if format == ExportFormat::ImageJpg {
                        self.processor.encode_jpeg(&page_images[0], 94)?
                    } else {
                        page_images[0].clone()
                    };
                    std::fs::write(&out_path, &payload)?;
                    u64::try_from(payload.len()).unwrap_or(0)
                } else {
                    let stem = out_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Pindain_Scan");
                    let ext = format.extension();
                    let mut total = 0u64;
                    for (idx, img_bytes) in page_images.iter().enumerate() {
                        let page_file = target_dir.join(format!("{stem}_p{}.{ext}", idx + 1));
                        let payload = if format == ExportFormat::ImageJpg {
                            self.processor.encode_jpeg(img_bytes, 94)?
                        } else {
                            img_bytes.clone()
                        };
                        std::fs::write(&page_file, &payload)?;
                        total = total.saturating_add(u64::try_from(payload.len()).unwrap_or(0));
                    }
                    total
                };
                Ok((out_path, total_written))
            }
        }
    }

    /// Exports all pages of `document_id` into a photo-matched PDF on disk.
    pub fn export_document_pdf(
        &self,
        document_id: &str,
        target_dir: &Path,
        file_name: &str,
    ) -> AppResult<(PathBuf, u64)> {
        self.export_document(document_id, target_dir, file_name, ExportFormat::PdfMatchPhoto)
    }

    /// Reloads documents from SQLite respecting the current sort order.
    pub fn reload_documents(&self, sort: SortOrder) -> AppResult<Vec<Document>> {
        self.storage.list_documents(None, sort)
    }
}
