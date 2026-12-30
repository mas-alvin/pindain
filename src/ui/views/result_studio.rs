//! Split-View OCR & Enhancement Studio matching `resultWindow.html` wired to real filters, SQLite, clipboard, and PDF export.

use std::sync::Arc;

use dioxus::prelude::*;

use crate::models::FilterPreset;
use crate::services::{AppServices, StorageRepository};
use crate::state::AppState;
use crate::ui::actions;
use crate::ui::icons::IconOcrLoader;

/// Split-view left image preview (`#F5F6F7`) + right editable OCR editor (`#FFFFFF`).
#[component]
pub fn ResultStudioView(mut state: Signal<AppState>) -> Element {
    let services = use_context::<Arc<AppServices>>();
    let snapshot = state.read().clone();
    let strings = snapshot.strings();
    let session = snapshot.ocr_session.clone();

    let active_doc_id = session.document_id.clone();
    let active_page_id = session.page_id.clone();
    let current_rot = session.rotation_deg;
    let current_filter = session.filter;
    let current_text = session.editable_text.clone();

    let svc_rot = services.clone();
    let svc_orig = services.clone();
    let svc_enh = services.clone();
    let svc_magic = services.clone();
    let svc_bw = services.clone();
    let svc_save = services.clone();
    let svc_copy = services.clone();

    rsx! {
        div { class: "result-container",
            div { class: "result-left",
                if let Some(ref preview_url) = session.preview_data_url {
                    img {
                        src: "{preview_url}",
                        style: "max-width:calc(100% - 40px); max-height:calc(100% - 68px); object-fit:contain; box-shadow:0 0 16px 0 rgba(0, 0, 0, 0.16); background:#FFFFFF;"
                    }
                } else {
                    div { class: "result-preview-card",
                        div { style: "font-size:13px; font-weight:600; color:#212121;", "No page loaded yet" }
                        p { style: "font-size:12px; color:#5A5A5A;", "Import a local image or capture a screen region to inspect and enhance it here." }
                    }
                }

                div { class: "result-left-controls",
                    button {
                        class: "btn-neutral",
                        onclick: move |_| {
                            let next_rot = (current_rot + 90) % 360;
                            actions::apply_studio_transform(svc_rot.clone(), state, next_rot, current_filter);
                        },
                        "Rotate 90° ({current_rot}°)"
                    }
                    button {
                        class: if current_filter == FilterPreset::Original { "btn-primary" } else { "btn-neutral" },
                        onclick: move |_| actions::apply_studio_transform(svc_orig.clone(), state, current_rot, FilterPreset::Original),
                        "Original"
                    }
                    button {
                        class: if current_filter == FilterPreset::AutoEnhance { "btn-primary" } else { "btn-neutral" },
                        onclick: move |_| actions::apply_studio_transform(svc_enh.clone(), state, current_rot, FilterPreset::AutoEnhance),
                        "Enhance"
                    }
                    button {
                        class: if current_filter == FilterPreset::MagicColor { "btn-primary" } else { "btn-neutral" },
                        onclick: move |_| actions::apply_studio_transform(svc_magic.clone(), state, current_rot, FilterPreset::MagicColor),
                        "Magic"
                    }
                    button {
                        class: if current_filter == FilterPreset::BlackAndWhite { "btn-primary" } else { "btn-neutral" },
                        onclick: move |_| actions::apply_studio_transform(svc_bw.clone(), state, current_rot, FilterPreset::BlackAndWhite),
                        "B&W"
                    }
                }
            }

            div { class: "result-right",
                textarea {
                    class: "result-editor-area",
                    value: "{session.editable_text}",
                    oninput: move |ev| {
                        let txt = ev.value();
                        state.write().ocr_session.editable_text = txt.clone();
                        if let (Some(pid), Some(did)) = (&active_page_id, &active_doc_id) {
                            let _ = svc_save.storage.update_page_ocr_text(pid, did, &txt);
                        }
                    },
                }

                if session.is_loading {
                    div { class: "lottie-overlay",
                        IconOcrLoader {}
                        span { style: "font-size:13px; color:#5A5A5A;", "Recognizing text..." }
                    }
                }

                div { class: "result-footer",
                    div { style: "display:flex; gap:8px;",
                        button {
                            class: "btn-outline",
                            onclick: move |_| {
                                let export_doc = state.read().ocr_session.document_id.clone();
                                state.write().open_save_path_modal("resultWindow", export_doc, "OCR_Export.pdf");
                            },
                            "{strings.export_pdf}"
                        }
                    }

                    button {
                        class: "result-copy-btn",
                        onclick: move |_| {
                            actions::copy_text_to_clipboard(svc_copy.clone(), state, current_text.clone());
                        },
                        "{strings.ocr_result_copy}"
                    }
                }
            }
        }
    }
}
