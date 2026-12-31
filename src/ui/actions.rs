//! Shared async UI action helpers connecting Dioxus views to `AppServices`.
//! All CPU-intensive image decoding, edge detection, perspective warping, and PDF exports
//! are offloaded onto `tokio::task::spawn_blocking` so the UI event loop stays non-blocking.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use image::GenericImageView;

use crate::models::{
    AiModelId, AppError, ClipType, Document, DocumentPage, DownloadStatus, ExportFormat,
    FilterPreset, QuadPoints, SelectionRect, ToastKind,
};
use crate::services::image_pipeline::{ImageProcessor, PureRustImageProcessor};
use crate::services::{AppServices, StorageRepository};
use crate::state::{AppRoute, AppState, ModalState, ToastBanner};

struct PreparedImport {
    doc: Document,
    page: DocumentPage,
    png_bytes: Vec<u8>,
    preview_url: String,
    orig_preview_url: Option<String>,
    orig_dims: (u32, u32),
    proc_dims: (u32, u32),
    all_docs: Vec<Document>,
}

/// Shows an error toast banner and dismisses it automatically after 5000ms (`toast.js`).
pub fn show_error_toast(mut state: Signal<AppState>, title: String, message: String) {
    state.write().toast = Some(ToastBanner {
        kind: ToastKind::Error,
        title,
        message,
    });
    spawn_forever(async move {
        tokio::time::sleep(Duration::from_millis(5000)).await;
        state.write().toast = None;
    });
}

/// Copies text to the OS clipboard and shows the dark toast pill for 2000ms (`resultWindow.html`).
pub fn copy_text_to_clipboard(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    text: String,
) {
    if let Err(err) = services.host.write_clipboard_text(&text) {
        let title = state.read().strings().notice.to_string();
        show_error_toast(state, title, err.to_string());
        return;
    }
    state.write().copy_pill_visible = true;
    spawn_forever(async move {
        tokio::time::sleep(Duration::from_millis(2000)).await;
        state.write().copy_pill_visible = false;
    });
}

/// Opens the OS file picker, imports a selected image into SQLite, and executes OCR in ResultStudio.
pub fn import_local_image_via_picker(services: Arc<AppServices>, state: Signal<AppState>) {
    spawn_forever(async move {
        let files = match services.host.pick_image_files().await {
            Ok(f) => f,
            Err(err) => {
                let title = state.read().strings().notice.to_string();
                show_error_toast(state, title, err.to_string());
                return;
            }
        };
        let Some(first_path) = files.into_iter().next() else {
            return;
        };
        import_path_and_run_ocr(services, state, first_path).await;
    });
}

fn prepare_studio_payload(
    services: &AppServices,
    doc: Document,
    page: DocumentPage,
    png_bytes: Vec<u8>,
    sort_order: crate::models::SortOrder,
) -> PreparedImport {
    let preview_url = services.processor.to_preview_data_url(&png_bytes, 1400);
    let orig_bytes = services
        .read_original_page_bytes(&page)
        .unwrap_or_else(|_| png_bytes.clone());
    let orig_dims = image::load_from_memory(&orig_bytes)
        .map(|im| im.dimensions())
        .unwrap_or((600, 800));
    let proc_dims = image::load_from_memory(&png_bytes)
        .map(|im| im.dimensions())
        .unwrap_or(orig_dims);
    let orig_preview_url = Some(services.processor.to_preview_data_url(&orig_bytes, 1000));
    let all_docs = services.reload_documents(sort_order).unwrap_or_default();
    PreparedImport {
        doc,
        page,
        png_bytes,
        preview_url,
        orig_preview_url,
        orig_dims,
        proc_dims,
        all_docs,
    }
}

/// Validates and imports an image path on a worker thread, auto-detects paper borders, and opens ResultStudio.
pub async fn import_path_and_run_ocr(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    path: PathBuf,
) {
    let (prev_route, folder_id, settings, sort_order, invalid_title, invalid_msg) = {
        let mut st = state.write();
        let prev = st.route.clone();
        let s = st.strings();
        let res = (
            prev,
            st.active_folder_id.clone(),
            st.settings.clone(),
            st.settings.sort_order,
            s.notice.to_string(),
            s.upload_format_limit.to_string(),
        );
        st.ocr_session.is_loading = true;
        st.ocr_session.preview_data_url = None;
        st.ocr_session.orig_preview_data_url = None;
        st.ocr_session.editable_text = "Scanning paper borders & enhancing image...".to_string();
        st.navigate(AppRoute::ResultStudio);
        res
    };

    let svc_bg = services.clone();
    let prepared_res = tokio::task::spawn_blocking(move || -> crate::models::AppResult<PreparedImport> {
        let (doc, page, png_bytes) = svc_bg.import_image_file(&path, &folder_id)?;
        Ok(prepare_studio_payload(
            &svc_bg, doc, page, png_bytes, sort_order,
        ))
    })
    .await;

    let prepared = match prepared_res {
        Ok(Ok(p)) => p,
        Ok(Err(err)) => {
            let mut st = state.write();
            st.ocr_session.is_loading = false;
            st.ocr_session.editable_text.clear();
            st.navigate(prev_route);
            drop(st);
            let detail = match err {
                AppError::Validation(_) => format!("{invalid_msg} ({err})"),
                other => format!("Failed loading image: {other}"),
            };
            show_error_toast(state, invalid_title, detail);
            return;
        }
        Err(join_err) => {
            let mut st = state.write();
            st.ocr_session.is_loading = false;
            st.navigate(prev_route);
            drop(st);
            show_error_toast(state, invalid_title, format!("Worker task error: {join_err}"));
            return;
        }
    };

    finish_prepared_and_ocr(services, state, prepared, ClipType::LocalFile, settings).await;
}

/// Captures a desktop screenshot (or falls back cleanly to sample scan PNG) and opens `CaptureCanvas`.
pub fn start_capture_session(services: Arc<AppServices>, mut state: Signal<AppState>) {
    let has_perm = services.host.has_capture_permission();
    if !has_perm {
        let mut st = state.write();
        st.dialog_locked = true;
        st.modal = ModalState::PermissionGuide;
        return;
    }

    spawn_forever(async move {
        let captured = match services.host.capture_source_image().await {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return,
            Err(_) => {
                match PureRustImageProcessor::generate_sample_scan_png(780, 440) {
                    Ok(bytes) => bytes,
                    Err(err) => {
                        let title = state.read().strings().notice.to_string();
                        show_error_toast(state, title, err.to_string());
                        return;
                    }
                }
            }
        };

        let preview_url = services.processor.to_preview_data_url(&captured, 1400);
        let mut st = state.write();
        st.ocr_session.clip_type = ClipType::Screenshot;
        st.ocr_session.capture_source_png = Some(captured);
        st.ocr_session.capture_preview_url = Some(preview_url);
        st.ocr_session.selection = SelectionRect::default();
        st.navigate(AppRoute::CaptureCanvas);
    });
}

/// Creates a real synthetic scan document on disk and in SQLite for instant verification.
pub fn create_sample_scan_document(services: Arc<AppServices>, mut state: Signal<AppState>) {
    spawn_forever(async move {
        let (folder_id, settings, sort_order) = {
            let mut st = state.write();
            st.ocr_session.is_loading = true;
            st.ocr_session.preview_data_url = None;
            st.ocr_session.orig_preview_data_url = None;
            st.navigate(AppRoute::ResultStudio);
            (
                st.active_folder_id.clone(),
                st.settings.clone(),
                st.settings.sort_order,
            )
        };
        let svc_bg = services.clone();
        let res = tokio::task::spawn_blocking(move || -> crate::models::AppResult<PreparedImport> {
            let png_bytes = PureRustImageProcessor::generate_sample_scan_png(640, 880)?;
            let title = format!("Scan_{}", chrono::Utc::now().format("%Y%m%d_%H%M%S"));
            let (doc, page, bytes) =
                svc_bg.import_png_bytes(&title, &png_bytes, &folder_id, ClipType::LocalFile)?;
            Ok(prepare_studio_payload(
                &svc_bg, doc, page, bytes, sort_order,
            ))
        })
        .await;

        if let Ok(Ok(prepared)) = res {
            finish_prepared_and_ocr(services, state, prepared, ClipType::LocalFile, settings).await;
        } else {
            state.write().ocr_session.is_loading = false;
        }
    });
}

/// Crops the active `CaptureCanvas` selection, saves to SQLite, and runs OCR in `ResultStudio`.
pub fn confirm_capture_crop(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    source_png: Vec<u8>,
    rect: SelectionRect,
) {
    spawn_forever(async move {
        let (folder_id, settings, sort_order) = {
            let mut st = state.write();
            st.ocr_session.is_loading = true;
            st.ocr_session.preview_data_url = None;
            st.ocr_session.orig_preview_data_url = None;
            st.navigate(AppRoute::ResultStudio);
            (
                st.active_folder_id.clone(),
                st.settings.clone(),
                st.settings.sort_order,
            )
        };
        let svc_bg = services.clone();
        let res = tokio::task::spawn_blocking(move || -> crate::models::AppResult<PreparedImport> {
            let (doc, page, cropped_png) =
                svc_bg.import_cropped_capture(&source_png, &rect, &folder_id)?;
            Ok(prepare_studio_payload(
                &svc_bg,
                doc,
                page,
                cropped_png,
                sort_order,
            ))
        })
        .await;

        match res {
            Ok(Ok(prepared)) => {
                finish_prepared_and_ocr(services, state, prepared, ClipType::Screenshot, settings)
                    .await;
            }
            Ok(Err(err)) => {
                state.write().ocr_session.is_loading = false;
                let title = state.read().strings().notice.to_string();
                show_error_toast(state, title, err.to_string());
            }
            Err(err) => {
                state.write().ocr_session.is_loading = false;
                let title = state.read().strings().notice.to_string();
                show_error_toast(state, title, format!("Worker failed: {err}"));
            }
        }
    });
}

async fn finish_prepared_and_ocr(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    prepared: PreparedImport,
    clip_type: ClipType,
    settings: crate::models::AppSettings,
) {
    let doc_id = prepared.doc.id.clone();
    let page_id = prepared.page.id.clone();
    let rot = prepared.page.rotation_deg;
    let flt = prepared.page.filter_mode;
    let quad = prepared.page.crop_quad;

    {
        let mut st = state.write();
        st.documents = prepared.all_docs;
        st.selected_document_id = Some(doc_id.clone());
        st.active_pages = vec![prepared.page];
        st.ocr_session.document_id = Some(doc_id.clone());
        st.ocr_session.page_id = Some(page_id.clone());
        st.ocr_session.clip_type = clip_type;
        st.ocr_session.image_base64 = None;
        st.ocr_session.preview_data_url = Some(prepared.preview_url);
        st.ocr_session.orig_preview_data_url = prepared.orig_preview_url;
        st.ocr_session.orig_dimensions = prepared.orig_dims;
        st.ocr_session.processed_dimensions = prepared.proc_dims;
        st.ocr_session.crop_quad = quad;
        st.ocr_session.crop_editing = false;
        st.ocr_session.active_corner_idx = None;
        st.ocr_session.rotation_deg = rot;
        st.ocr_session.filter = flt;
        st.ocr_session.last_ai_report = None;
        st.ocr_session.is_loading = true;
        st.ocr_session.editable_text.clear();
        st.navigate(AppRoute::ResultStudio);
    }

    match services.run_ocr(&prepared.png_bytes, &settings).await {
        Ok(resp) => {
            let text = resp.to_plain_text();
            let _ = services.storage.update_page_ocr_text(&page_id, &doc_id, &text);
            let mut st = state.write();
            st.ocr_session.is_loading = false;
            st.ocr_session.ocr_result = resp;
            st.ocr_session.editable_text = text.clone();
            if let Some(p) = st.active_pages.first_mut() {
                p.ocr_text = text;
            }
        }
        Err(err) => {
            let mut st = state.write();
            st.ocr_session.is_loading = false;
            let title = st.strings().notice.to_string();
            drop(st);
            show_error_toast(state, title, err.to_string());
        }
    }
}

/// Loads an existing persisted document from SQLite into `ResultStudio` without blocking UI.
pub fn open_document_in_studio(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    doc_id: String,
) {
    {
        let mut st = state.write();
        st.ocr_session.is_loading = true;
        st.ocr_session.preview_data_url = None;
        st.ocr_session.orig_preview_data_url = None;
        st.navigate(AppRoute::ResultStudio);
    }

    spawn_forever(async move {
        let svc_bg = services.clone();
        let doc_id_bg = doc_id.clone();
        let res = tokio::task::spawn_blocking(move || -> crate::models::AppResult<_> {
            let pages = svc_bg.storage.list_pages(&doc_id_bg)?;
            let first_page = pages
                .first()
                .cloned()
                .ok_or_else(|| AppError::NotFound("Document has no pages".into()))?;
            let png_bytes = svc_bg.read_page_bytes(&first_page)?;
            let proc_dims = image::load_from_memory(&png_bytes)
                .map(|im| im.dimensions())
                .unwrap_or((600, 800));
            let preview_url = svc_bg.processor.to_preview_data_url(&png_bytes, 1400);
            let orig_bytes = svc_bg
                .read_original_page_bytes(&first_page)
                .unwrap_or(png_bytes);
            let orig_dims = image::load_from_memory(&orig_bytes)
                .map(|im| im.dimensions())
                .unwrap_or(proc_dims);
            let orig_url = Some(svc_bg.processor.to_preview_data_url(&orig_bytes, 1000));
            Ok((pages, first_page, preview_url, orig_url, orig_dims, proc_dims))
        })
        .await;

        match res {
            Ok(Ok((pages, first_page, preview_url, orig_url, orig_dims, proc_dims))) => {
                let mut st = state.write();
                st.selected_document_id = Some(doc_id.clone());
                st.active_pages = pages;
                st.ocr_session.document_id = Some(doc_id);
                st.ocr_session.page_id = Some(first_page.id);
                st.ocr_session.image_base64 = None;
                st.ocr_session.preview_data_url = Some(preview_url);
                st.ocr_session.orig_preview_data_url = orig_url;
                st.ocr_session.orig_dimensions = orig_dims;
                st.ocr_session.processed_dimensions = proc_dims;
                st.ocr_session.crop_quad = first_page.crop_quad;
                st.ocr_session.crop_editing = false;
                st.ocr_session.active_corner_idx = None;
                st.ocr_session.rotation_deg = first_page.rotation_deg;
                st.ocr_session.filter = first_page.filter_mode;
                st.ocr_session.last_ai_report = None;
                st.ocr_session.editable_text = first_page.ocr_text;
                st.ocr_session.is_loading = false;
            }
            Ok(Err(err)) => {
                state.write().ocr_session.is_loading = false;
                let title = state.read().strings().notice.to_string();
                show_error_toast(state, title, err.to_string());
            }
            Err(err) => {
                state.write().ocr_session.is_loading = false;
                let title = state.read().strings().notice.to_string();
                show_error_toast(state, title, format!("Worker failed: {err}"));
            }
        }
    });
}

/// Applies real rotation & image filter via `PureRustImageProcessor` (preserving active crop quad) off-thread.
pub fn apply_studio_transform(
    services: Arc<AppServices>,
    state: Signal<AppState>,
    rotation_deg: u16,
    filter: FilterPreset,
) {
    let quad = state.read().ocr_session.crop_quad;
    apply_studio_quad_crop(services, state, rotation_deg, quad, filter);
}

/// Applies an updated 4-corner `QuadPoints` crop, rotation, and scan filter to the active page off-thread.
pub fn apply_studio_quad_crop(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    rotation_deg: u16,
    crop_quad: QuadPoints,
    filter: FilterPreset,
) {
    let (mut page, sort_order, settings) = {
        let mut st = state.write();
        let sort = st.settings.sort_order;
        let settings = st.settings.clone();
        match st.active_pages.first().cloned() {
            Some(p) => {
                st.ocr_session.is_loading = true;
                st.ocr_session.rotation_deg = rotation_deg % 360;
                st.ocr_session.crop_quad = crop_quad;
                st.ocr_session.filter = filter;
                st.ocr_session.crop_editing = false;
                st.ocr_session.active_corner_idx = None;
                (p, sort, settings)
            }
            None => {
                st.ocr_session.rotation_deg = rotation_deg % 360;
                st.ocr_session.crop_quad = crop_quad;
                st.ocr_session.filter = filter;
                st.ocr_session.crop_editing = false;
                st.ocr_session.active_corner_idx = None;
                return;
            }
        }
    };

    spawn_forever(async move {
        let svc_bg = services.clone();
        let res = tokio::task::spawn_blocking(move || -> crate::models::AppResult<_> {
            let (png_bytes, ai_report) = svc_bg.apply_page_transform_with_settings(
                &mut page,
                rotation_deg,
                crop_quad,
                filter,
                &settings,
            )?;
            let proc_dims = image::load_from_memory(&png_bytes)
                .map(|im| im.dimensions())
                .unwrap_or((600, 800));
            let url = svc_bg.processor.to_preview_data_url(&png_bytes, 1400);
            let docs = svc_bg.reload_documents(sort_order)?;
            Ok((page, url, proc_dims, docs, ai_report))
        })
        .await;

        match res {
            Ok(Ok((updated_page, url, proc_dims, docs, ai_report))) => {
                let mut st = state.write();
                st.ocr_session.is_loading = false;
                st.ocr_session.rotation_deg = updated_page.rotation_deg;
                st.ocr_session.crop_quad = updated_page.crop_quad;
                st.ocr_session.filter = updated_page.filter_mode;
                st.ocr_session.last_ai_report = ai_report;
                st.ocr_session.processed_dimensions = proc_dims;
                st.ocr_session.preview_data_url = Some(url);
                st.ocr_session.image_base64 = None;
                st.documents = docs;
                if let Some(p) = st.active_pages.first_mut() {
                    *p = updated_page;
                }
            }
            Ok(Err(err)) => {
                state.write().ocr_session.is_loading = false;
                let title = state.read().strings().notice.to_string();
                show_error_toast(state, title, err.to_string());
            }
            Err(err) => {
                state.write().ocr_session.is_loading = false;
                let title = state.read().strings().notice.to_string();
                show_error_toast(state, title, format!("Worker failed: {err}"));
            }
        }
    });
}

/// Re-runs automatic paper corner detection on `_orig.png` inside Crop editing mode off-thread.
pub fn auto_detect_studio_crop(services: Arc<AppServices>, mut state: Signal<AppState>) {
    let page = {
        let st = state.read();
        st.active_pages.first().cloned()
    };
    let Some(page) = page else {
        return;
    };
    spawn_forever(async move {
        let svc_bg = services.clone();
        let res = tokio::task::spawn_blocking(move || -> crate::models::AppResult<QuadPoints> {
            let orig_bytes = svc_bg.read_original_page_bytes(&page)?;
            svc_bg.processor.detect_document_quad(&orig_bytes)
        })
        .await;
        if let Ok(Ok(quad)) = res {
            state.write().ocr_session.crop_quad = quad;
        }
    });
}

/// Exports a persisted document in the chosen `ExportFormat` (`PdfMatchPhoto`, `PdfA4`, `ImageJpg`, `ImagePng`) off-thread.
pub fn run_export_job(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    document_id: String,
    target_dir: PathBuf,
    file_name: String,
    format: ExportFormat,
) {
    let down_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(1))
        .unwrap_or(1);

    let formatted_name = format.with_matching_extension(&file_name);

    {
        let mut st = state.write();
        st.begin_download(down_id, formatted_name.clone(), 0);
        if let Some(item) = st.downloads.iter_mut().find(|d| d.down_id == down_id) {
            item.status = DownloadStatus::Downloading;
        }
    }

    spawn_forever(async move {
        let svc_bg = services.clone();
        let name_bg = formatted_name.clone();
        let res = tokio::task::spawn_blocking(move || {
            svc_bg.export_document(&document_id, &target_dir, &name_bg, format)
        })
        .await;

        let mut st = state.write();
        if let Some(item) = st.downloads.iter_mut().find(|d| d.down_id == down_id) {
            match res {
                Ok(Ok((out_path, bytes))) => {
                    item.status = DownloadStatus::Done;
                    item.total_bytes = bytes;
                    item.offset_bytes = bytes;
                    item.target_path = Some(out_path.to_string_lossy().into_owned());
                    let _ = services.storage.record_export_job(item);
                }
                Ok(Err(err)) => {
                    item.status = DownloadStatus::Failed;
                    item.error_message = Some(err.to_string());
                    let _ = services.storage.record_export_job(item);
                }
                Err(join_err) => {
                    item.status = DownloadStatus::Failed;
                    item.error_message = Some(format!("Export worker failed: {join_err}"));
                    let _ = services.storage.record_export_job(item);
                }
            }
        }
    });
}

/// Convenience wrapper exporting photo-matched PDF inside `target_dir`.
pub fn run_pdf_export_job(
    services: Arc<AppServices>,
    state: Signal<AppState>,
    document_id: String,
    target_dir: PathBuf,
    file_name: String,
) {
    run_export_job(
        services,
        state,
        document_id,
        target_dir,
        file_name,
        ExportFormat::PdfMatchPhoto,
    );
}

/// Refreshes local ONNX Runtime & model verification status in `AppState`.
pub fn refresh_ai_status(services: Arc<AppServices>, mut state: Signal<AppState>) {
    let status = services.ai_runtime.engine_status();
    state.write().ai_status = status;
}

/// Handles `Magic Pro` button in ResultStudio: runs offline ONNX immediately if ready, or opens guided setup prompt.
pub fn click_magic_pro_filter(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    rotation_deg: u16,
) {
    let status = services.ai_runtime.engine_status();
    state.write().ai_status = status.clone();
    if status.is_magic_pro_ready() {
        apply_studio_transform(services, state, rotation_deg, FilterPreset::AiMagicPro);
    } else {
        let mut st = state.write();
        st.dialog_locked = true;
        st.modal = ModalState::AiSetupPrompt {
            pending_rotation_deg: rotation_deg,
        };
    }
}

/// Downloads ONNX Runtime (if missing) + Core `SPAN 2x` model, verifies SHA-256, and updates UI state live.
pub fn install_ai_core_pack(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    auto_apply_rot: Option<u16>,
) {
    spawn_forever(async move {
        let status_before = services.ai_runtime.engine_status();
        state.write().ai_status = status_before.clone();

        if !status_before.runtime_installed {
            {
                let mut st = state.write();
                st.ai_status.runtime_downloading = true;
                st.ai_status.active_download_label = Some("Downloading ONNX Runtime (0%)...".into());
                st.ai_status.last_error = None;
            }
            let rt_res = services
                .ai_runtime
                .download_runtime(|pct| {
                    state.write().ai_status.active_download_label =
                        Some(format!("Downloading ONNX Runtime ({pct}%)..."));
                })
                .await;
            if let Err(err) = rt_res {
                let mut st = state.write();
                st.ai_status = services.ai_runtime.engine_status();
                let title = st.strings().notice.to_string();
                drop(st);
                show_error_toast(state, title, err.to_string());
                return;
            }
        }

        if !services.ai_runtime.engine_status().core_ready {
            {
                let mut st = state.write();
                st.ai_status.runtime_downloading = true;
                st.ai_status.active_download_label = Some("Downloading SPAN 2x Core (0%)...".into());
                st.ai_status.last_error = None;
            }
            let model_res = services
                .ai_runtime
                .download_model(AiModelId::Span2xText, |pct| {
                    state.write().ai_status.active_download_label =
                        Some(format!("Downloading SPAN 2x Core ({pct}%)..."));
                })
                .await;
            if let Err(err) = model_res {
                let mut st = state.write();
                st.ai_status = services.ai_runtime.engine_status();
                let title = st.strings().notice.to_string();
                drop(st);
                show_error_toast(state, title, err.to_string());
                return;
            }
        }

        state.write().ai_status = services.ai_runtime.engine_status();
        if let Some(rot) = auto_apply_rot
            && state.read().ai_status.is_magic_pro_ready()
        {
            apply_studio_transform(services, state, rot, FilterPreset::AiMagicPro);
        }
    });
}

/// Downloads and verifies only the platform ONNX Runtime dynamic library (`v1.31.0`).
pub fn install_ai_runtime_only(services: Arc<AppServices>, mut state: Signal<AppState>) {
    spawn_forever(async move {
        {
            let mut st = state.write();
            st.ai_status.runtime_downloading = true;
            st.ai_status.active_download_label = Some("Downloading ONNX Runtime (0%)...".into());
        }
        let res = services
            .ai_runtime
            .download_runtime(|pct| {
                state.write().ai_status.active_download_label =
                    Some(format!("Downloading ONNX Runtime ({pct}%)..."));
            })
            .await;
        let mut st = state.write();
        st.ai_status = services.ai_runtime.engine_status();
        if let Err(err) = res {
            let title = st.strings().notice.to_string();
            drop(st);
            show_error_toast(state, title, err.to_string());
        }
    });
}

/// Downloads and SHA-256 verifies a registered `.onnx` model pack.
pub fn install_ai_model_pack(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    model_id: AiModelId,
) {
    spawn_forever(async move {
        let title_label = model_id.spec().title;
        {
            let mut st = state.write();
            st.ai_status.runtime_downloading = true;
            st.ai_status.active_download_label = Some(format!("Downloading {title_label} (0%)..."));
        }
        let res = services
            .ai_runtime
            .download_model(model_id, |pct| {
                state.write().ai_status.active_download_label =
                    Some(format!("Downloading {title_label} ({pct}%)..."));
            })
            .await;
        let mut st = state.write();
        st.ai_status = services.ai_runtime.engine_status();
        if let Err(err) = res {
            let title = st.strings().notice.to_string();
            drop(st);
            show_error_toast(state, title, err.to_string());
        }
    });
}

/// Deletes an installed `.onnx` model pack from `<app_data_dir>/ai_models/`.
pub fn remove_ai_model_pack(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    model_id: AiModelId,
) {
    if let Err(err) = services.ai_runtime.remove_model(model_id) {
        let title = state.read().strings().notice.to_string();
        show_error_toast(state, title, err.to_string());
    }
    state.write().ai_status = services.ai_runtime.engine_status();
}

/// Opens OS file picker to import a local `.onnx` model (when `Some(id)`) or `libonnxruntime` (`None`).
pub fn import_local_ai_asset(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    target_model: Option<AiModelId>,
) {
    spawn_forever(async move {
        let (label, exts): (&'static str, &'static [&'static str]) = if target_model.is_some() {
            ("ONNX Model (*.onnx)", &["onnx"])
        } else {
            ("ONNX Runtime Shared Library", &["so", "dll", "dylib"])
        };
        let picked = match services.host.pick_file_with_extension(label, exts).await {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(err) => {
                let title = state.read().strings().notice.to_string();
                show_error_toast(state, title, err.to_string());
                return;
            }
        };

        let res = match target_model {
            Some(id) => services.ai_runtime.import_local_model(&picked, id),
            None => services.ai_runtime.import_local_runtime(&picked),
        };
        state.write().ai_status = services.ai_runtime.engine_status();
        if let Err(err) = res {
            let title = state.read().strings().notice.to_string();
            show_error_toast(state, title, err.to_string());
        }
    });
}

/// Runs OCR on the active document page in ResultStudio (downloads lightweight ONNX OCR pack first if absent).
pub fn run_or_install_studio_ocr(services: Arc<AppServices>, mut state: Signal<AppState>) {
    let (page_opt, settings, status) = {
        let st = state.read();
        (
            st.active_pages.first().cloned(),
            st.settings.clone(),
            services.ai_runtime.engine_status(),
        )
    };
    let Some(page) = page_opt else {
        return;
    };

    if settings.offline_mode && !status.is_offline_ocr_ready() {
        spawn_forever(async move {
            let notice_title = state.read().strings().notice.to_string();
            if !status.runtime_installed {
                state.write().ai_status.runtime_downloading = true;
                state.write().ai_status.active_download_label =
                    Some("Downloading ONNX Runtime (0%)...".into());
                if let Err(err) = services
                    .ai_runtime
                    .download_runtime(|pct| {
                        state.write().ai_status.active_download_label =
                            Some(format!("Downloading ONNX Runtime ({pct}%)..."));
                    })
                    .await
                {
                    state.write().ai_status = services.ai_runtime.engine_status();
                    show_error_toast(state, notice_title, err.to_string());
                    return;
                }
            }

            for model_id in [AiModelId::OcrDetV3, AiModelId::OcrRecLatin] {
                let model_state = services.ai_runtime.engine_status().model_state(model_id);
                if !matches!(
                    model_state,
                    crate::models::AiPackInstallState::InstalledVerified
                ) {
                    let label = model_id.spec().title;
                    state.write().ai_status.runtime_downloading = true;
                    state.write().ai_status.active_download_label =
                        Some(format!("Downloading {label} (0%)..."));
                    if let Err(err) = services
                        .ai_runtime
                        .download_model(model_id, |pct| {
                            state.write().ai_status.active_download_label =
                                Some(format!("Downloading {label} ({pct}%)..."));
                        })
                        .await
                    {
                        state.write().ai_status = services.ai_runtime.engine_status();
                        show_error_toast(state, notice_title, err.to_string());
                        return;
                    }
                }
            }

            state.write().ai_status = services.ai_runtime.engine_status();
            execute_studio_ocr(services, state, page, settings).await;
        });
    } else {
        spawn_forever(async move {
            execute_studio_ocr(services, state, page, settings).await;
        });
    }
}

async fn execute_studio_ocr(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    page: DocumentPage,
    settings: crate::models::AppSettings,
) {
    state.write().ocr_session.is_loading = true;
    let svc_read = services.clone();
    let page_id = page.id.clone();
    let doc_id = page.document_id.clone();
    let png_res = tokio::task::spawn_blocking(move || svc_read.read_page_bytes(&page)).await;

    let png_bytes = match png_res {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(err)) => {
            state.write().ocr_session.is_loading = false;
            let title = state.read().strings().notice.to_string();
            show_error_toast(state, title, err.to_string());
            return;
        }
        Err(join_err) => {
            state.write().ocr_session.is_loading = false;
            let title = state.read().strings().notice.to_string();
            show_error_toast(state, title, format!("Worker failed: {join_err}"));
            return;
        }
    };

    match services.run_ocr(&png_bytes, &settings).await {
        Ok(resp) => {
            let text = resp.to_plain_text();
            let _ = services
                .storage
                .update_page_ocr_text(&page_id, &doc_id, &text);
            let mut st = state.write();
            st.ocr_session.is_loading = false;
            st.ocr_session.ocr_result = resp;
            st.ocr_session.editable_text = text.clone();
            if let Some(p) = st.active_pages.first_mut() {
                p.ocr_text = text;
            }
        }
        Err(err) => {
            state.write().ocr_session.is_loading = false;
            let title = state.read().strings().notice.to_string();
            show_error_toast(state, title, err.to_string());
        }
    }
}
