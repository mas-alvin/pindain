//! Shared async UI action helpers connecting Dioxus views to `AppServices`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dioxus::prelude::*;

use crate::models::{
    ClipType, DocumentPage, DownloadStatus, FilterPreset, SelectionRect, ToastKind,
};
use crate::services::image_pipeline::{ImageProcessor, PureRustImageProcessor};
use crate::services::{AppServices, StorageRepository};
use crate::state::{AppRoute, AppState, ModalState, ToastBanner};

/// Shows an error toast banner and dismisses it automatically after 5000ms (`toast.js`).
pub fn show_error_toast(mut state: Signal<AppState>, title: String, message: String) {
    state.write().toast = Some(ToastBanner {
        kind: ToastKind::Error,
        title,
        message,
    });
    spawn(async move {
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
    spawn(async move {
        tokio::time::sleep(Duration::from_millis(2000)).await;
        state.write().copy_pill_visible = false;
    });
}

/// Opens the OS file picker, imports a selected image into SQLite, and executes OCR in ResultStudio.
pub fn import_local_image_via_picker(services: Arc<AppServices>, state: Signal<AppState>) {
    spawn(async move {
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

/// Validates and imports an image path, then populates ResultStudio and runs OCR.
pub async fn import_path_and_run_ocr(
    services: Arc<AppServices>,
    state: Signal<AppState>,
    path: PathBuf,
) {
    let (folder_id, settings, sort_order, invalid_title, invalid_msg) = {
        let st = state.read();
        let s = st.strings();
        (
            st.active_folder_id.clone(),
            st.settings.clone(),
            st.settings.sort_order,
            s.notice.to_string(),
            s.upload_format_limit.to_string(),
        )
    };

    let (doc, page, png_bytes) = match services.import_image_file(&path, &folder_id) {
        Ok(res) => res,
        Err(_) => {
            show_error_toast(state, invalid_title, invalid_msg);
            return;
        }
    };

    finish_import_and_ocr(services, state, doc, page, png_bytes, ClipType::LocalFile, settings, sort_order).await;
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

    spawn(async move {
        let captured = match services.host.capture_source_image().await {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return,
            Err(_) => {
                // Clean-room fallback on headless/minimal environments without grim/scrot.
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

        let preview_url = services.processor.to_png_data_url(&captured);
        let mut st = state.write();
        st.ocr_session.clip_type = ClipType::Screenshot;
        st.ocr_session.capture_source_png = Some(captured);
        st.ocr_session.capture_preview_url = Some(preview_url);
        st.ocr_session.selection = SelectionRect::default();
        st.navigate(AppRoute::CaptureCanvas);
    });
}

/// Creates a real synthetic scan document on disk and in SQLite for instant verification.
pub fn create_sample_scan_document(services: Arc<AppServices>, state: Signal<AppState>) {
    spawn(async move {
        let Ok(png_bytes) = PureRustImageProcessor::generate_sample_scan_png(640, 880) else {
            return;
        };
        let (folder_id, settings, sort_order) = {
            let st = state.read();
            (
                st.active_folder_id.clone(),
                st.settings.clone(),
                st.settings.sort_order,
            )
        };
        let title = format!("Scan_{}", chrono::Utc::now().format("%Y%m%d_%H%M%S"));
        if let Ok((doc, page, bytes)) =
            services.import_png_bytes(&title, &png_bytes, &folder_id, ClipType::LocalFile)
        {
            finish_import_and_ocr(
                services,
                state,
                doc,
                page,
                bytes,
                ClipType::LocalFile,
                settings,
                sort_order,
            )
            .await;
        }
    });
}

/// Crops the active `CaptureCanvas` selection, saves to SQLite, and runs OCR in `ResultStudio`.
pub fn confirm_capture_crop(
    services: Arc<AppServices>,
    state: Signal<AppState>,
    source_png: Vec<u8>,
    rect: SelectionRect,
) {
    spawn(async move {
        let (folder_id, settings, sort_order) = {
            let st = state.read();
            (
                st.active_folder_id.clone(),
                st.settings.clone(),
                st.settings.sort_order,
            )
        };
        let (doc, page, cropped_png) =
            match services.import_cropped_capture(&source_png, &rect, &folder_id) {
                Ok(res) => res,
                Err(err) => {
                    let title = state.read().strings().notice.to_string();
                    show_error_toast(state, title, err.to_string());
                    return;
                }
            };
        finish_import_and_ocr(
            services,
            state,
            doc,
            page,
            cropped_png,
            ClipType::Screenshot,
            settings,
            sort_order,
        )
        .await;
    });
}

#[allow(clippy::too_many_arguments)]
async fn finish_import_and_ocr(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    doc: crate::models::Document,
    page: DocumentPage,
    png_bytes: Vec<u8>,
    clip_type: ClipType,
    settings: crate::models::AppSettings,
    sort_order: crate::models::SortOrder,
) {
    let preview_url = services.processor.to_png_data_url(&png_bytes);
    let b64 = services.processor.encode_base64(&png_bytes);
    let doc_id = doc.id.clone();
    let page_id = page.id.clone();

    {
        let mut st = state.write();
        if let Ok(all_docs) = services.reload_documents(sort_order) {
            st.documents = all_docs;
        }
        st.selected_document_id = Some(doc_id.clone());
        st.active_pages = vec![page];
        st.ocr_session.document_id = Some(doc_id.clone());
        st.ocr_session.page_id = Some(page_id.clone());
        st.ocr_session.clip_type = clip_type;
        st.ocr_session.image_base64 = Some(b64);
        st.ocr_session.preview_data_url = Some(preview_url);
        st.ocr_session.rotation_deg = 0;
        st.ocr_session.filter = FilterPreset::Original;
        st.ocr_session.is_loading = true;
        st.ocr_session.editable_text.clear();
        st.navigate(AppRoute::ResultStudio);
    }

    match services.run_ocr(&png_bytes, &settings).await {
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

/// Loads an existing persisted document from SQLite into `ResultStudio`.
pub fn open_document_in_studio(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    doc_id: String,
) {
    let Ok(pages) = services.storage.list_pages(&doc_id) else {
        return;
    };
    let Some(first_page) = pages.first().cloned() else {
        return;
    };
    let Ok(png_bytes) = services.read_page_bytes(&first_page) else {
        return;
    };
    let preview_url = services.processor.to_png_data_url(&png_bytes);
    let b64 = services.processor.encode_base64(&png_bytes);

    let mut st = state.write();
    st.selected_document_id = Some(doc_id.clone());
    st.active_pages = pages;
    st.ocr_session.document_id = Some(doc_id);
    st.ocr_session.page_id = Some(first_page.id);
    st.ocr_session.image_base64 = Some(b64);
    st.ocr_session.preview_data_url = Some(preview_url);
    st.ocr_session.rotation_deg = first_page.rotation_deg;
    st.ocr_session.filter = first_page.filter_mode;
    st.ocr_session.editable_text = first_page.ocr_text;
    st.ocr_session.is_loading = false;
    st.navigate(AppRoute::ResultStudio);
}

/// Applies real rotation & image filter via `PureRustImageProcessor` and persists to disk/SQLite.
pub fn apply_studio_transform(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    rotation_deg: u16,
    filter: FilterPreset,
) {
    let mut page = {
        let st = state.read();
        match st.active_pages.first() {
            Some(p) => p.clone(),
            None => {
                drop(st);
                let mut st_w = state.write();
                st_w.ocr_session.rotation_deg = rotation_deg % 360;
                st_w.ocr_session.filter = filter;
                return;
            }
        }
    };

    match services.apply_page_transform(&mut page, rotation_deg, filter) {
        Ok(png_bytes) => {
            let url = services.processor.to_png_data_url(&png_bytes);
            let b64 = services.processor.encode_base64(&png_bytes);
            let mut st = state.write();
            st.ocr_session.rotation_deg = page.rotation_deg;
            st.ocr_session.filter = page.filter_mode;
            st.ocr_session.preview_data_url = Some(url);
            st.ocr_session.image_base64 = Some(b64);
            if let Some(p) = st.active_pages.first_mut() {
                *p = page;
            }
        }
        Err(err) => {
            let title = state.read().strings().notice.to_string();
            show_error_toast(state, title, err.to_string());
        }
    }
}

/// Exports a persisted document to PDF inside `target_dir` and updates `DownloadProgress` state.
pub fn run_pdf_export_job(
    services: Arc<AppServices>,
    mut state: Signal<AppState>,
    document_id: String,
    target_dir: PathBuf,
    file_name: String,
) {
    let down_id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(1))
        .unwrap_or(1);

    {
        let mut st = state.write();
        st.begin_download(down_id, file_name.clone(), 0);
        if let Some(item) = st.downloads.iter_mut().find(|d| d.down_id == down_id) {
            item.status = DownloadStatus::Downloading;
        }
    }

    spawn(async move {
        let res = services.export_document_pdf(&document_id, &target_dir, &file_name);
        let mut st = state.write();
        if let Some(item) = st.downloads.iter_mut().find(|d| d.down_id == down_id) {
            match res {
                Ok((out_path, bytes)) => {
                    item.status = DownloadStatus::Done;
                    item.total_bytes = bytes;
                    item.offset_bytes = bytes;
                    item.target_path = Some(out_path.to_string_lossy().into_owned());
                    let _ = services.storage.record_export_job(item);
                }
                Err(err) => {
                    item.status = DownloadStatus::Failed;
                    item.error_message = Some(err.to_string());
                    let _ = services.storage.record_export_job(item);
                }
            }
        }
    });
}
