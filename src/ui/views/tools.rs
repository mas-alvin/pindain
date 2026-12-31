//! Unified Quick Tools grid and PDF/Scan Tools hub shared across Desktop/Web and Mobile UI.

use std::sync::Arc;

use dioxus::prelude::*;

use crate::models::ExportFormat;
use crate::services::AppServices;
use crate::state::{AppRoute, AppState, ModalState};
use crate::ui::actions;
use crate::ui::icons::{
    IconCrownGold, IconInfinityBadge, IconSearch, IconToolAllGrid, IconToolIdCard,
    IconToolImportFile, IconToolImportImage, IconToolPdf, IconToolQr, IconToolScan, IconToolSign,
};

fn trigger_doc_export(mut state: Signal<AppState>, format: ExportFormat) {
    let target = {
        let st = state.read();
        st.selected_document_id
            .clone()
            .or_else(|| st.documents.first().map(|d| d.id.clone()))
    };
    if let Some(doc_id) = target {
        let base_name = {
            let st = state.read();
            st.documents
                .iter()
                .find(|d| d.id == doc_id)
                .map(|d| d.title.clone())
                .unwrap_or_else(|| "Pindain_Scan".to_string())
        };
        state.write().open_save_path_modal_with_format(
            "tools",
            Some(doc_id),
            &base_name,
            format,
        );
    } else {
        let title = state.read().strings().notice.to_string();
        actions::show_error_toast(
            state,
            title,
            "Belum ada dokumen; silakan Scan atau Impor Gambar dulu.".to_string(),
        );
    }
}

fn open_latest_for_word_or_studio(services: Arc<AppServices>, state: Signal<AppState>) {
    let doc_id_opt = {
        let st = state.read();
        st.selected_document_id
            .clone()
            .or_else(|| st.documents.first().map(|d| d.id.clone()))
    };
    if let Some(doc_id) = doc_id_opt {
        actions::open_document_in_studio(services, state, doc_id);
    } else {
        actions::import_local_image_via_picker(services, state);
    }
}

/// Renders the 8 quick action tiles matching the Mobile screenshot & Web Quick Tools bar.
#[component]
pub fn QuickToolsSection(mut state: Signal<AppState>, is_mobile: bool) -> Element {
    let services = use_context::<Arc<AppServices>>();
    let snapshot = state.read().clone();
    let strings = snapshot.strings();

    let svc_scan = services.clone();
    let svc_img = services.clone();
    let svc_file = services.clone();
    let svc_id = services.clone();
    let svc_sign = services.clone();
    let svc_qr = services.clone();

    let grid_class = if is_mobile {
        "mobile-tools-grid"
    } else {
        "quick-tools-grid-desktop"
    };

    rsx! {
        div { class: "{grid_class}",
            button {
                class: "quick-tile-btn",
                onclick: move |_| actions::import_local_image_via_picker(svc_scan.clone(), state),
                div { class: "quick-tile-icon-box mint", IconToolScan {} }
                span { class: "quick-tile-label", "{strings.scan_action}" }
            }
            button {
                class: "quick-tile-btn",
                onclick: move |_| state.write().navigate(AppRoute::Tools),
                div { class: "quick-tile-icon-box red", IconToolPdf {} }
                span { class: "quick-tile-label", "{strings.pdf_tools}" }
            }
            button {
                class: "quick-tile-btn",
                onclick: move |_| actions::import_local_image_via_picker(svc_img.clone(), state),
                div { class: "quick-tile-icon-box blue", IconToolImportImage {} }
                span { class: "quick-tile-label", "{strings.import_image}" }
            }
            button {
                class: "quick-tile-btn",
                onclick: move |_| actions::import_local_image_via_picker(svc_file.clone(), state),
                div { class: "quick-tile-icon-box blue", IconToolImportFile {} }
                span { class: "quick-tile-label", "{strings.import_file}" }
            }
            button {
                class: "quick-tile-btn",
                onclick: move |_| actions::import_local_image_via_picker(svc_id.clone(), state),
                div { class: "quick-tile-icon-box mint", IconToolIdCard {} }
                span { class: "quick-tile-label", "{strings.id_card}" }
            }
            button {
                class: "quick-tile-btn",
                onclick: move |_| open_latest_for_word_or_studio(svc_sign.clone(), state),
                span { class: "quick-tile-badge", "Free" }
                div { class: "quick-tile-icon-box mint", IconToolSign {} }
                span { class: "quick-tile-label", "{strings.sign_doc}" }
            }
            button {
                class: "quick-tile-btn",
                onclick: move |_| actions::start_capture_session(svc_qr.clone(), state),
                div { class: "quick-tile-icon-box mint", IconToolQr {} }
                span { class: "quick-tile-label", "{strings.scan_qr}" }
            }
            button {
                class: "quick-tile-btn",
                onclick: move |_| state.write().navigate(AppRoute::Tools),
                div { class: "quick-tile-icon-box mint", IconToolAllGrid {} }
                span { class: "quick-tile-label", "{strings.all_tools}" }
            }
        }
    }
}

/// Full Tools hub (`Alat` tab on Mobile & Web/Desktop sidebar).
#[component]
pub fn ToolsView(mut state: Signal<AppState>) -> Element {
    let services = use_context::<Arc<AppServices>>();
    let snapshot = state.read().clone();
    let strings = snapshot.strings();
    let is_mobile =
        cfg!(any(target_os = "android", target_os = "ios"))
            || snapshot.viewport == crate::state::ViewportMode::Mobile;

    let svc_scan = services.clone();
    let svc_ocr = services.clone();
    let svc_clip = services.clone();
    let svc_sample = services.clone();
    let svc_studio = services.clone();

    rsx! {
        div { class: if is_mobile { "mobile-scroll-wrap" } else { "" },
            if is_mobile {
                div { class: "mobile-top-header",
                    div { class: "mobile-search-pill",
                        IconSearch {}
                        input {
                            class: "mobile-search-input",
                            r#type: "search",
                            placeholder: "{strings.search_placeholder}",
                            value: "{snapshot.search_query}",
                            oninput: move |ev| state.write().search_query = ev.value(),
                        }
                    }
                    button {
                        class: "free-badge-pill",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.dialog_locked = true;
                            st.modal = ModalState::QuotaGate { is_logged_in: false };
                        },
                        IconInfinityBadge {}
                        span { "Free" }
                    }
                    button {
                        class: "crown-icon-btn",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.dialog_locked = true;
                            st.modal = ModalState::QuotaGate { is_logged_in: true };
                        },
                        IconCrownGold {}
                    }
                }
            }

            div { class: "tools-hub-wrap",
                h2 { style: "font-size:19px; font-weight:700; color:#1F2329;", "{strings.tab_tools}" }

                div { class: "tools-category-card",
                    div { style: "font-size:14px; font-weight:700; color:#1F2329;", "{strings.quick_tools}" }
                    div { class: "tools-cards-grid",
                        button {
                            class: "tool-feature-card",
                            onclick: move |_| actions::import_local_image_via_picker(svc_scan.clone(), state),
                            div { class: "quick-tile-icon-box mint", IconToolScan {} }
                            div { style: "display:flex; flex-direction:column; gap:2px;",
                                span { style: "font-size:13px; font-weight:600; color:#1F2329;", "{strings.scan_action}" }
                                span { style: "font-size:11px; color:#646A73;", "Auto Crop & Clear" }
                            }
                        }
                        button {
                            class: "tool-feature-card",
                            onclick: move |_| open_latest_for_word_or_studio(svc_ocr.clone(), state),
                            div { class: "quick-tile-icon-box blue", IconToolImportImage {} }
                            div { style: "display:flex; flex-direction:column; gap:2px;",
                                span { style: "font-size:13px; font-weight:600; color:#1F2329;", "{strings.action_to_word}" }
                                span { style: "font-size:11px; color:#646A73;", "OCR & Editable Text" }
                            }
                        }
                        button {
                            class: "tool-feature-card",
                            onclick: move |_| actions::start_capture_session(svc_clip.clone(), state),
                            div { class: "quick-tile-icon-box mint", IconToolQr {} }
                            div { style: "display:flex; flex-direction:column; gap:2px;",
                                span { style: "font-size:13px; font-weight:600; color:#1F2329;", "{strings.ocr_screenshot}" }
                                span { style: "font-size:11px; color:#646A73;", "Capture Region" }
                            }
                        }
                        button {
                            class: "tool-feature-card",
                            onclick: move |_| actions::create_sample_scan_document(svc_sample.clone(), state),
                            div { class: "quick-tile-icon-box mint", IconToolIdCard {} }
                            div { style: "display:flex; flex-direction:column; gap:2px;",
                                span { style: "font-size:13px; font-weight:600; color:#1F2329;", "Sample Scan" }
                                span { style: "font-size:11px; color:#646A73;", "Instant Test Doc" }
                            }
                        }
                    }
                }

                div { class: "tools-category-card",
                    div { style: "font-size:14px; font-weight:700; color:#1F2329;", "{strings.pdf_tools}" }
                    div { class: "tools-cards-grid",
                        button {
                            class: "tool-feature-card",
                            onclick: move |_| trigger_doc_export(state, ExportFormat::PdfMatchPhoto),
                            div { class: "quick-tile-icon-box red", IconToolPdf {} }
                            div { style: "display:flex; flex-direction:column; gap:2px;",
                                span { style: "font-size:13px; font-weight:600; color:#1F2329;", "{strings.export_pdf}" }
                                span { style: "font-size:11px; color:#646A73;", "Match Photo Size" }
                            }
                        }
                        button {
                            class: "tool-feature-card",
                            onclick: move |_| trigger_doc_export(state, ExportFormat::PdfA4),
                            div { class: "quick-tile-icon-box red", IconToolPdf {} }
                            div { style: "display:flex; flex-direction:column; gap:2px;",
                                span { style: "font-size:13px; font-weight:600; color:#1F2329;", "PDF A4" }
                                span { style: "font-size:11px; color:#646A73;", "Standard Print Page" }
                            }
                        }
                        button {
                            class: "tool-feature-card",
                            onclick: move |_| trigger_doc_export(state, ExportFormat::ImageJpg),
                            div { class: "quick-tile-icon-box blue", IconToolImportFile {} }
                            div { style: "display:flex; flex-direction:column; gap:2px;",
                                span { style: "font-size:13px; font-weight:600; color:#1F2329;", "Save JPG" }
                                span { style: "font-size:11px; color:#646A73;", "High Clarity JPEG" }
                            }
                        }
                        button {
                            class: "tool-feature-card",
                            onclick: move |_| open_latest_for_word_or_studio(svc_studio.clone(), state),
                            div { class: "quick-tile-icon-box mint", IconToolSign {} }
                            div { style: "display:flex; flex-direction:column; gap:2px;",
                                span { style: "font-size:13px; font-weight:600; color:#1F2329;", "{strings.sign_doc}" }
                                span { style: "font-size:11px; color:#646A73;", "4-Corner Crop & Filter" }
                            }
                        }
                    }
                }
            }
        }
    }
}
