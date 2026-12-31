//! Modal dialogs wired to live OS pickers, SQLite settings, PDF exporter, and file manager.

use std::path::PathBuf;
use std::sync::Arc;

use dioxus::prelude::*;

use crate::models::{DownloadItem, DownloadStatus, ExportFormat, FilterPreset};
use crate::services::{AppServices, StorageRepository};
use crate::state::{AppState, ModalState};
use crate::ui::actions;
use crate::ui::icons::{
    IconFolder, IconSuccessBadge, IconWarningBadge, PermissionGuideIllustration,
};

/// Renders the active modal overlay when `AppState::modal` is not `ModalState::None`.
#[component]
pub fn ModalOverlay(mut state: Signal<AppState>) -> Element {
    let services = use_context::<Arc<AppServices>>();
    let snapshot = state.read().clone();
    let strings = snapshot.strings();

    match &snapshot.modal {
        ModalState::None => rsx! {},
        ModalState::SavePath(draft) => {
            let file_name = draft.file_name.clone();
            let export_format = draft.export_format;
            let format_value = match export_format {
                ExportFormat::PdfMatchPhoto => "pdf_match",
                ExportFormat::PdfA4 => "pdf_a4",
                ExportFormat::DocxDocument => "docx",
                ExportFormat::ImageJpg => "img_jpg",
                ExportFormat::ImagePng => "img_png",
            };
            let doc_id_opt = draft.document_id.clone();
            let dir_display = if draft.selected_directory.is_empty() {
                snapshot.settings.save_path.clone()
            } else {
                draft.selected_directory.clone()
            };
            let target_file = file_name.clone();
            let target_dir_str = dir_display.clone();
            let svc_browse = services.clone();
            let svc_confirm = services.clone();

            rsx! {
                div { class: "modal-backdrop",
                    div { class: "modal-save-path",
                        div { class: "save-row",
                            IconFolder {}
                            input {
                                class: "save-path-input",
                                style: "max-width:none; font-weight:500; color:#212121;",
                                r#type: "text",
                                value: "{file_name}",
                                oninput: move |ev| {
                                    let val = ev.value();
                                    let mut st = state.write();
                                    if let ModalState::SavePath(ref mut d) = st.modal {
                                        d.file_name = val;
                                    }
                                }
                            }
                        }
                        div { class: "save-row",
                            span { class: "save-label", "Format" }
                            select {
                                class: "sort-select",
                                style: "flex:1;",
                                value: "{format_value}",
                                onchange: move |ev| {
                                    let fmt = match ev.value().as_str() {
                                        "pdf_a4" => ExportFormat::PdfA4,
                                        "docx" => ExportFormat::DocxDocument,
                                        "img_jpg" => ExportFormat::ImageJpg,
                                        "img_png" => ExportFormat::ImagePng,
                                        _ => ExportFormat::PdfMatchPhoto,
                                    };
                                    let mut st = state.write();
                                    if let ModalState::SavePath(ref mut d) = st.modal {
                                        d.export_format = fmt;
                                        d.file_name = fmt.with_matching_extension(&d.file_name);
                                    }
                                },
                                option { value: "pdf_match", "{ExportFormat::PdfMatchPhoto.label()}" }
                                option { value: "pdf_a4", "{ExportFormat::PdfA4.label()}" }
                                option { value: "docx", "{ExportFormat::DocxDocument.label()}" }
                                option { value: "img_jpg", "{ExportFormat::ImageJpg.label()}" }
                                option { value: "img_png", "{ExportFormat::ImagePng.label()}" }
                            }
                        }
                        div { class: "save-row",
                            span { class: "save-label", "{strings.download_to}" }
                            input {
                                class: "save-path-input",
                                r#type: "text",
                                value: "{dir_display}",
                                oninput: move |ev| {
                                    let val = ev.value();
                                    let mut st = state.write();
                                    if let ModalState::SavePath(ref mut d) = st.modal {
                                        d.selected_directory = val;
                                    }
                                }
                            }
                            button {
                                class: "save-browse-btn",
                                onclick: move |_| {
                                    let svc = svc_browse.clone();
                                    spawn(async move {
                                        if let Ok(Some(chosen)) = svc.host.pick_export_directory().await {
                                            let path_str = chosen.to_string_lossy().into_owned();
                                            let mut st = state.write();
                                            if let ModalState::SavePath(ref mut d) = st.modal {
                                                d.selected_directory = path_str;
                                            }
                                        }
                                    });
                                },
                                "{strings.download_browse}"
                            }
                        }
                        div { class: "save-btn-wrap",
                            button {
                                class: "save-cancel-btn",
                                onclick: move |_| state.write().close_modal(),
                                "{strings.dialog_cancel}"
                            }
                            button {
                                class: "btn-blue",
                                onclick: move |_| {
                                    let chosen_dir = {
                                        let mut st = state.write();
                                        let resolved = if target_dir_str.trim().is_empty() {
                                            st.settings.save_path.clone()
                                        } else {
                                            target_dir_str.clone()
                                        };
                                        st.settings.save_path = resolved.clone();
                                        let _ = svc_confirm.storage.save_settings(&st.settings);
                                        resolved
                                    };
                                    if let Some(ref doc_id) = doc_id_opt {
                                        actions::run_export_job(
                                            svc_confirm.clone(),
                                            state,
                                            doc_id.clone(),
                                            PathBuf::from(chosen_dir),
                                            target_file.clone(),
                                            export_format,
                                        );
                                    } else {
                                        let title = state.read().strings().notice.to_string();
                                        state.write().close_modal();
                                        actions::show_error_toast(
                                            state,
                                            title,
                                            "No active document selected for export".into(),
                                        );
                                    }
                                },
                                "{strings.dialog_confirm}"
                            }
                        }
                    }
                }
            }
        }
        ModalState::DownloadProgress { active_down_id } => {
            let down_id = *active_down_id;
            let active_item = snapshot
                .downloads
                .iter()
                .find(|d| d.down_id == down_id)
                .cloned();

            let Some(item) = active_item else {
                return rsx! {};
            };

            let speed_line = if item.total_bytes == 0 {
                format!(
                    "{}/s - {}",
                    DownloadItem::format_bytes(item.speed_bytes_per_sec),
                    DownloadItem::format_bytes(item.offset_bytes)
                )
            } else {
                format!(
                    "{}/s - {} / {}",
                    DownloadItem::format_bytes(item.speed_bytes_per_sec),
                    DownloadItem::format_bytes(item.offset_bytes),
                    DownloadItem::format_bytes(item.total_bytes)
                )
            };
            let pct_width = item
                .progress_percent()
                .map(|p| format!("{p:.1}%"))
                .unwrap_or_else(|| "30%".to_string());
            let is_indeterminate = item.total_bytes == 0;
            let target_path = item.target_path.clone();
            let err_msg = item.error_message.clone().unwrap_or_default();
            let svc_reveal = services.clone();

            rsx! {
                div { class: "modal-backdrop",
                    div { class: "modal-download",
                        match item.status {
                            DownloadStatus::Ready => rsx! {
                                div { class: "progress-center",
                                    p { class: "dl-status", "{strings.download_ready}" }
                                    button {
                                        class: "dl-ok-btn",
                                        onclick: move |_| state.write().close_modal(),
                                        "{strings.dialog_cancel}"
                                    }
                                }
                            },
                            DownloadStatus::Downloading => rsx! {
                                div { class: "progress-wrap",
                                    p { class: "dl-title", "{item.file_name}" }
                                    p { class: "dl-status", "{strings.download_wait}" }
                                    div { class: "dl-track",
                                        div {
                                            class: if is_indeterminate { "dl-fill indeterminate" } else { "dl-fill" },
                                            style: if is_indeterminate { "" } else { "width: {pct_width};" }
                                        }
                                    }
                                    p { class: "dl-speed", "{speed_line}" }
                                }
                            },
                            DownloadStatus::Done => rsx! {
                                div { class: "progress-center",
                                    IconSuccessBadge {}
                                    p { class: "dl-status", "{strings.download_complete}" }
                                    if let Some(ref tp) = target_path {
                                        p { style: "font-size:12px; color:#5A5A5A; word-break:break-all;", "{tp}" }
                                    }
                                    div { class: "dl-actions-row",
                                        button {
                                            class: "dl-open-folder",
                                            onclick: move |_| {
                                                if let Some(ref tp) = target_path {
                                                    let _ = svc_reveal.host.reveal_in_file_manager(&PathBuf::from(tp));
                                                }
                                                state.write().close_modal();
                                            },
                                            "{strings.open_directory}"
                                        }
                                        button {
                                            class: "dl-ok-btn",
                                            onclick: move |_| state.write().close_modal(),
                                            "{strings.dialog_confirm}"
                                        }
                                    }
                                }
                            },
                            DownloadStatus::Failed => rsx! {
                                div { class: "progress-center",
                                    IconWarningBadge {}
                                    p { class: "dl-status", "{strings.download_failed}" }
                                    if !err_msg.is_empty() {
                                        p { style: "font-size:12px; color:#FF6F6F;", "{err_msg}" }
                                    }
                                    button {
                                        class: "dl-ok-btn",
                                        onclick: move |_| state.write().close_modal(),
                                        "{strings.dialog_confirm}"
                                    }
                                }
                            },
                        }
                    }
                }
            }
        }
        ModalState::PermissionGuide => rsx! {
            div { class: "modal-backdrop",
                div { class: "modal-auth",
                    p { class: "auth-desc", "{strings.ocr_permission_check}" }
                    PermissionGuideIllustration {}
                    button {
                        class: "btn-primary",
                        onclick: move |_| state.write().close_modal(),
                        "{strings.dialog_confirm}"
                    }
                }
            }
        },
        ModalState::QuotaGate { is_logged_in } => {
            let logged = *is_logged_in;
            let msg = if logged {
                strings.ocr_time_runout
            } else {
                strings.ocr_time_unsigned
            };
            let cta = if logged {
                strings.dialog_to_upgrade
            } else {
                strings.dialog_to_login
            };
            let base = snapshot
                .settings
                .endpoints
                .workspace_url
                .trim_end_matches("/file/recent")
                .to_string();
            let svc_ext = services.clone();
            rsx! {
                div { class: "modal-backdrop",
                    div { class: "modal-save-path",
                        p { style: "font-size:16px; font-weight:600; color:#212121;", "{strings.notice}" }
                        p { style: "font-size:14px; color:#5A5A5A; line-height:1.5;", "{msg}" }
                        div { class: "save-btn-wrap",
                            button {
                                class: "save-cancel-btn",
                                onclick: move |_| state.write().close_modal(),
                                "{strings.dialog_cancel}"
                            }
                            button {
                                class: "btn-primary",
                                onclick: move |_| {
                                    let target = if logged {
                                        format!("{base}/premium/index")
                                    } else {
                                        format!("{base}/user/login")
                                    };
                                    let _ = svc_ext.host.open_external_url(&target);
                                    state.write().close_modal();
                                },
                                "{cta}"
                            }
                        }
                    }
                }
            }
        }
        ModalState::AiSetupPrompt {
            pending_rotation_deg,
        } => {
            let rot = *pending_rotation_deg;
            let svc_install = services.clone();
            let svc_fb = services.clone();
            rsx! {
                div { class: "modal-backdrop",
                    div { class: "modal-save-path", style: "width:min(540px, 92vw); gap:12px;",
                        p { style: "font-size:16px; font-weight:700; color:#1F2329;", "Magic Pro · Offline ONNX AI" }
                        p { style: "font-size:13px; color:#5A5A5A; line-height:1.5;",
                            "Magic Pro uses local ONNX Runtime + SPAN 2x (~13 MB total one-time download, 100% offline afterward) to restore small handwriting strokes and sharpen blurry text. Install now or use classical Crisp Fallback."
                        }
                        div { class: "save-btn-wrap", style: "flex-wrap:wrap;",
                            button {
                                class: "save-cancel-btn",
                                style: "display:flex; justify-content:center; align-items:center;",
                                onclick: move |_| state.write().close_modal(),
                                "{strings.dialog_cancel}"
                            }
                            button {
                                class: "btn-neutral",
                                style: "display:flex; justify-content:center; align-items:center;",
                                onclick: move |_| {
                                    state.write().close_modal();
                                    actions::apply_studio_transform(
                                        svc_fb.clone(),
                                        state,
                                        rot,
                                        FilterPreset::AiMagicPro,
                                    );
                                },
                                "Use Crisp Fallback"
                            }
                            button {
                                class: "btn-primary",
                                style: "display:flex; justify-content:center; align-items:center;",
                                onclick: move |_| {
                                    state.write().close_modal();
                                    actions::install_ai_core_pack(
                                        svc_install.clone(),
                                        state,
                                        Some(rot),
                                    );
                                },
                                "Install Core AI (~13 MB)"
                            }
                        }
                    }
                }
            }
        }
    }
}
