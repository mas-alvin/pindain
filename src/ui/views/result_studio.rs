//! Split-View OCR & Enhancement Studio matching `src/components/resultWindow/resultWindow.html`.

use dioxus::prelude::*;

use crate::models::{FilterPreset, ToastKind};
use crate::state::{AppState, ToastBanner};
use crate::ui::icons::IconOcrLoader;

/// Split-view left image preview (`#F5F6F7`) + right editable OCR editor (`#FFFFFF`).
#[component]
pub fn ResultStudioView(mut state: Signal<AppState>) -> Element {
    let snapshot = state.read().clone();
    let strings = snapshot.strings();
    let session = snapshot.ocr_session.clone();

    let filter_css = match session.filter {
        FilterPreset::Original => "none",
        FilterPreset::AutoEnhance => "contrast(1.2) brightness(1.03)",
        FilterPreset::MagicColor => "contrast(1.35) saturate(1.2)",
        FilterPreset::Grayscale => "grayscale(100%)",
        FilterPreset::BlackAndWhite => "grayscale(100%) contrast(1.8)",
    };
    let transform_css = format!("rotate({}deg)", session.rotation_deg);
    let preview_style = format!("filter: {filter_css}; transform: {transform_css};");

    rsx! {
        div { class: "result-container",
            div { class: "result-left",
                div { class: "result-preview-card", style: "{preview_style}",
                    div { style: "font-size:13px; font-weight:600; color:#212121;", "Document Preview ({session.filter.as_str()})" }
                    div { style: "width:220px; height:14px; background:#E2E8F0; border-radius:2px;" }
                    div { style: "width:180px; height:10px; background:#CBD5E1; border-radius:2px;" }
                    div { style: "width:205px; height:10px; background:#CBD5E1; border-radius:2px;" }
                    div { style: "width:150px; height:10px; background:#CBD5E1; border-radius:2px;" }
                    div { style: "margin-top:8px; height:64px; border:1px dashed #19BCAA; border-radius:2px; display:flex; align-items:center; justify-content:center; color:#19BCAA; font-size:12px;",
                        "Rotation: {session.rotation_deg} deg"
                    }
                }
                div { class: "result-left-controls",
                    button {
                        class: "btn-neutral",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ocr_session.rotation_deg = (st.ocr_session.rotation_deg + 90) % 360;
                        },
                        "Rotate 90°"
                    }
                    button {
                        class: if session.filter == FilterPreset::Original { "btn-primary" } else { "btn-neutral" },
                        onclick: move |_| state.write().ocr_session.filter = FilterPreset::Original,
                        "Original"
                    }
                    button {
                        class: if session.filter == FilterPreset::AutoEnhance { "btn-primary" } else { "btn-neutral" },
                        onclick: move |_| state.write().ocr_session.filter = FilterPreset::AutoEnhance,
                        "Enhance"
                    }
                    button {
                        class: if session.filter == FilterPreset::MagicColor { "btn-primary" } else { "btn-neutral" },
                        onclick: move |_| state.write().ocr_session.filter = FilterPreset::MagicColor,
                        "Magic"
                    }
                    button {
                        class: if session.filter == FilterPreset::BlackAndWhite { "btn-primary" } else { "btn-neutral" },
                        onclick: move |_| state.write().ocr_session.filter = FilterPreset::BlackAndWhite,
                        "B&W"
                    }
                }
            }

            div { class: "result-right",
                textarea {
                    class: "result-editor-area",
                    value: "{session.editable_text}",
                    oninput: move |ev| state.write().ocr_session.editable_text = ev.value(),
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
                            class: "btn-neutral",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.ocr_session.is_loading = !st.ocr_session.is_loading;
                            },
                            if session.is_loading { "Stop Loader" } else { "Preview Loader" }
                        }
                        button {
                            class: "btn-neutral",
                            onclick: move |_| {
                                let mut st = state.write();
                                let s = st.strings();
                                st.toast = Some(ToastBanner {
                                    kind: ToastKind::Error,
                                    title: s.notice.to_string(),
                                    message: s.ocr_failed_toast.to_string(),
                                });
                            },
                            "Test Error"
                        }
                        button {
                            class: "btn-outline",
                            onclick: move |_| {
                                state.write().open_save_path_modal("resultWindow", "OCR_Export.pdf");
                            },
                            "{strings.export_pdf}"
                        }
                    }

                    button {
                        class: "result-copy-btn",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.copy_pill_visible = !st.copy_pill_visible;
                        },
                        "{strings.ocr_result_copy}"
                    }
                }
            }
        }
    }
}
