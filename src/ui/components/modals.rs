//! Modal dialogs: SavePath (`528x300`), DownloadProgress (`558x228`), PermissionGuide, and QuotaGate.

use dioxus::prelude::*;

use crate::models::{DownloadItem, DownloadStatus};
use crate::state::{AppState, ModalState};
use crate::ui::icons::{
    IconFolder, IconSuccessBadge, IconWarningBadge, PermissionGuideIllustration,
};

/// Renders the active modal overlay when `AppState::modal` is not `ModalState::None`.
#[component]
pub fn ModalOverlay(mut state: Signal<AppState>) -> Element {
    let snapshot = state.read().clone();
    let strings = snapshot.strings();

    match &snapshot.modal {
        ModalState::None => rsx! {},
        ModalState::SavePath(draft) => {
            let file_name = draft.file_name.clone();
            let dir_display = if draft.selected_directory.is_empty() {
                "~/Downloads".to_string()
            } else {
                draft.selected_directory.clone()
            };
            let target_file = file_name.clone();

            rsx! {
                div { class: "modal-backdrop",
                    div { class: "modal-save-path",
                        div { class: "save-row",
                            IconFolder {}
                            span { class: "save-filename", "{file_name}" }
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
                                    let mut st = state.write();
                                    if let ModalState::SavePath(ref mut d) = st.modal {
                                        d.selected_directory = "/home/user/Documents/PindainExports".to_string();
                                    }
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
                                    let mut st = state.write();
                                    if let ModalState::SavePath(ref d) = st.modal {
                                        st.settings.save_path = d.selected_directory.clone();
                                    }
                                    st.begin_download(1001, target_file.clone(), 1_420_000);
                                    if let Some(item) = st.downloads.last_mut() {
                                        item.status = DownloadStatus::Downloading;
                                        item.offset_bytes = 640_000;
                                        item.speed_bytes_per_sec = 420_000;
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

            rsx! {
                div { class: "modal-backdrop",
                    div { class: "modal-download",
                        match item.status {
                            DownloadStatus::Ready => rsx! {
                                div { class: "progress-center",
                                    p { class: "dl-status", "{strings.download_ready}" }
                                    button {
                                        class: "btn-neutral",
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
                                    div { style: "display:flex; gap:8px; margin-top:8px;",
                                        button {
                                            class: "btn-primary",
                                            onclick: move |_| {
                                                let mut st = state.write();
                                                if let Some(d) = st.downloads.iter_mut().find(|x| x.down_id == down_id) {
                                                    d.status = DownloadStatus::Done;
                                                    d.offset_bytes = d.total_bytes;
                                                }
                                            },
                                            "{strings.download_complete}"
                                        }
                                        button {
                                            class: "btn-neutral",
                                            onclick: move |_| {
                                                let mut st = state.write();
                                                if let Some(d) = st.downloads.iter_mut().find(|x| x.down_id == down_id) {
                                                    d.status = DownloadStatus::Failed;
                                                }
                                            },
                                            "{strings.download_failed}"
                                        }
                                    }
                                }
                            },
                            DownloadStatus::Done => rsx! {
                                div { class: "progress-center",
                                    IconSuccessBadge {}
                                    p { class: "dl-status", "{strings.download_complete}" }
                                    div { style: "display:flex; gap:10px;",
                                        button {
                                            class: "dl-open-folder",
                                            onclick: move |_| state.write().close_modal(),
                                            "{strings.open_directory}"
                                        }
                                        button {
                                            class: "btn-neutral",
                                            style: "height:44px;",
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
                                    button {
                                        class: "btn-neutral",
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
            let msg = if *is_logged_in {
                strings.ocr_time_runout
            } else {
                strings.ocr_time_unsigned
            };
            let cta = if *is_logged_in {
                strings.dialog_to_upgrade
            } else {
                strings.dialog_to_login
            };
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
                                onclick: move |_| state.write().close_modal(),
                                "{cta}"
                            }
                        }
                    }
                }
            }
        }
    }
}
