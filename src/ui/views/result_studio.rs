//! Split-View OCR & Enhancement Studio matching `resultWindow.html`
//! wired to 4-corner paper crop, local illumination scan filters, SQLite, clipboard, and exports.

use std::sync::Arc;

use dioxus::prelude::*;

use crate::models::{ExportFormat, FilterPreset, NormalizedPoint, QuadPoints};
use crate::services::{AppServices, StorageRepository};
use crate::state::{AppRoute, AppState, ViewportMode};
use crate::ui::actions;
use crate::ui::icons::{IconArrowLeft, IconOcrLoader};

fn set_quad_corner(quad: &mut QuadPoints, idx: usize, nx: f32, ny: f32) {
    let pt = NormalizedPoint {
        x: nx.clamp(0.0, 1.0),
        y: ny.clamp(0.0, 1.0),
    };
    match idx {
        0 => quad.top_left = pt,
        1 => quad.top_right = pt,
        2 => quad.bottom_right = pt,
        _ => quad.bottom_left = pt,
    }
}

fn nearest_corner_index(quad: &QuadPoints, nx: f32, ny: f32) -> usize {
    let corners = [
        quad.top_left,
        quad.top_right,
        quad.bottom_right,
        quad.bottom_left,
    ];
    let mut best_i = 0usize;
    let mut best_d = f32::MAX;
    for (i, c) in corners.iter().enumerate() {
        let d = (c.x - nx).powi(2) + (c.y - ny).powi(2);
        if d < best_d {
            best_d = d;
            best_i = i;
        }
    }
    best_i
}

/// Split-view left image/crop preview (`#F5F6F7`) + right editable OCR editor (`#FFFFFF`).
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
    let current_quad = session.crop_quad;
    let is_crop_mode = session.crop_editing;
    let current_text = session.editable_text.clone();
    let is_mobile =
        cfg!(any(target_os = "android", target_os = "ios")) || snapshot.viewport == ViewportMode::Mobile;

    let (ow, oh) = session.orig_dimensions;
    let scale = (380.0 / f64::from(ow.max(1))).min(440.0 / f64::from(oh.max(1)));
    let box_w = (f64::from(ow.max(1)) * scale).round().clamp(180.0, 380.0);
    let box_h = (f64::from(oh.max(1)) * scale).round().clamp(180.0, 440.0);

    let tl_x = f64::from(current_quad.top_left.x) * box_w;
    let tl_y = f64::from(current_quad.top_left.y) * box_h;
    let tr_x = f64::from(current_quad.top_right.x) * box_w;
    let tr_y = f64::from(current_quad.top_right.y) * box_h;
    let br_x = f64::from(current_quad.bottom_right.x) * box_w;
    let br_y = f64::from(current_quad.bottom_right.y) * box_h;
    let bl_x = f64::from(current_quad.bottom_left.x) * box_w;
    let bl_y = f64::from(current_quad.bottom_left.y) * box_h;
    let poly_points = format!("{tl_x:.1},{tl_y:.1} {tr_x:.1},{tr_y:.1} {br_x:.1},{br_y:.1} {bl_x:.1},{bl_y:.1}");

    let svc_rot = services.clone();
    let svc_orig = services.clone();
    let svc_crisp = services.clone();
    let svc_enh = services.clone();
    let svc_magic = services.clone();
    let svc_magic_pro = services.clone();
    let svc_bw = services.clone();
    let svc_auto_crop = services.clone();
    let svc_apply_crop = services.clone();
    let svc_save = services.clone();
    let svc_copy = services.clone();

    rsx! {
        div { style: "display:flex; flex-direction:column; width:100%; height:100%;",
            if is_mobile {
                div { class: "mobile-subview-header",
                    button {
                        class: "btn-neutral",
                        style: "border:none; background:transparent; padding:0 6px;",
                        onclick: move |_| state.write().navigate(AppRoute::Workspace),
                        IconArrowLeft {}
                        span { "{strings.back_label}" }
                    }
                    span { style: "font-size:15px; font-weight:700; color:#1F2329;", "{strings.ocr_result_title}" }
                    button {
                        class: "btn-primary",
                        style: "height:30px; min-height:30px; padding:0 12px; font-size:12px;",
                        onclick: move |_| {
                            let export_doc = state.read().ocr_session.document_id.clone();
                            state.write().open_save_path_modal_with_format(
                                "resultWindow",
                                export_doc,
                                "Scan_Document.pdf",
                                ExportFormat::PdfMatchPhoto,
                            );
                        },
                        "{strings.export_pdf}"
                    }
                }
            }
        div { class: "result-container",
            div { class: "result-left",
                if is_crop_mode {
                    if let Some(ref orig_url) = session.orig_preview_data_url {
                        div {
                            class: "crop-stage-box",
                            style: "width:{box_w:.0}px; height:{box_h:.0}px;",
                            onmousedown: move |ev| {
                                let coords = ev.data().element_coordinates();
                                let nx = (coords.x / box_w).clamp(0.0, 1.0) as f32;
                                let ny = (coords.y / box_h).clamp(0.0, 1.0) as f32;
                                let mut st = state.write();
                                let idx = nearest_corner_index(&st.ocr_session.crop_quad, nx, ny);
                                st.ocr_session.active_corner_idx = Some(idx);
                                set_quad_corner(&mut st.ocr_session.crop_quad, idx, nx, ny);
                            },
                            onmousemove: move |ev| {
                                let corner = state.read().ocr_session.active_corner_idx;
                                if let Some(idx) = corner {
                                    let coords = ev.data().element_coordinates();
                                    let nx = (coords.x / box_w).clamp(0.0, 1.0) as f32;
                                    let ny = (coords.y / box_h).clamp(0.0, 1.0) as f32;
                                    let mut st = state.write();
                                    set_quad_corner(&mut st.ocr_session.crop_quad, idx, nx, ny);
                                }
                            },
                            onmouseup: move |_| {
                                state.write().ocr_session.active_corner_idx = None;
                            },
                            onmouseleave: move |_| {
                                state.write().ocr_session.active_corner_idx = None;
                            },
                            img {
                                src: "{orig_url}",
                                style: "width:100%; height:100%; display:block; pointer-events:none; user-select:none;"
                            }
                            svg {
                                style: "position:absolute; inset:0; pointer-events:none; z-index:3;",
                                width: "{box_w:.0}",
                                height: "{box_h:.0}",
                                view_box: "0 0 {box_w:.0} {box_h:.0}",
                                polygon {
                                    points: "{poly_points}",
                                    fill: "rgba(25, 188, 170, 0.14)",
                                    stroke: "#19BCAA",
                                    stroke_width: "2",
                                }
                            }
                            div { class: "crop-corner-dot", style: "left:{tl_x:.1}px; top:{tl_y:.1}px;" }
                            div { class: "crop-corner-dot", style: "left:{tr_x:.1}px; top:{tr_y:.1}px;" }
                            div { class: "crop-corner-dot", style: "left:{br_x:.1}px; top:{br_y:.1}px;" }
                            div { class: "crop-corner-dot", style: "left:{bl_x:.1}px; top:{bl_y:.1}px;" }
                        }
                    }

                    div { class: "result-left-controls",
                        button {
                            class: "btn-neutral",
                            onclick: move |_| actions::auto_detect_studio_crop(svc_auto_crop.clone(), state),
                            "Auto Detect"
                        }
                        button {
                            class: "btn-neutral",
                            onclick: move |_| {
                                state.write().ocr_session.crop_quad = QuadPoints::default();
                            },
                            "Full Frame"
                        }
                        button {
                            class: "btn-neutral",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.ocr_session.crop_editing = false;
                                st.ocr_session.active_corner_idx = None;
                            },
                            "{strings.dialog_cancel}"
                        }
                        button {
                            class: "btn-primary",
                            onclick: move |_| {
                                actions::apply_studio_quad_crop(
                                    svc_apply_crop.clone(),
                                    state,
                                    current_rot,
                                    current_quad,
                                    current_filter,
                                );
                            },
                            "Apply Crop"
                        }
                    }
                } else {
                    div { style: "flex:1; min-height:0; width:100%; display:flex; align-items:center; justify-content:center; overflow:hidden;",
                        if let Some(ref preview_url) = session.preview_data_url {
                            img {
                                src: "{preview_url}",
                                style: "max-width:100%; max-height:100%; object-fit:contain; box-shadow:0 0 16px 0 rgba(0, 0, 0, 0.16); background:#FFFFFF;"
                            }
                        } else if session.is_loading {
                            div { class: "result-preview-card", style: "align-items:center; text-align:center; padding:28px;",
                                IconOcrLoader {}
                                div { style: "font-size:13px; font-weight:600; color:#212121;", "Scanning paper borders & enhancing..." }
                            }
                        } else {
                            div { class: "result-preview-card",
                                div { style: "font-size:13px; font-weight:600; color:#212121;", "No page loaded yet" }
                                p { style: "font-size:12px; color:#5A5A5A;", "Import a local image or capture a screen region to inspect and enhance it here." }
                            }
                        }
                    }

                    div { class: "result-left-controls", style: "gap:6px; padding:2px 0; flex-shrink:0;",
                        button {
                            class: "btn-neutral",
                            onclick: move |_| {
                                let next_rot = (current_rot + 90) % 360;
                                actions::apply_studio_transform(svc_rot.clone(), state, next_rot, current_filter);
                            },
                            "Rotate 90° ({current_rot}°)"
                        }
                        button {
                            class: "btn-neutral",
                            onclick: move |_| {
                                state.write().ocr_session.crop_editing = true;
                            },
                            "Crop"
                        }
                        button {
                            class: if current_filter == FilterPreset::Original { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| actions::apply_studio_transform(svc_orig.clone(), state, current_rot, FilterPreset::Original),
                            "Original"
                        }
                        button {
                            class: if current_filter == FilterPreset::CamScannerCrisp { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| actions::apply_studio_transform(svc_crisp.clone(), state, current_rot, FilterPreset::CamScannerCrisp),
                            "Crisp Gray"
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
                            class: if current_filter == FilterPreset::AiMagicPro { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| actions::click_magic_pro_filter(svc_magic_pro.clone(), state, current_rot),
                            "Magic Pro"
                        }
                        button {
                            class: if current_filter == FilterPreset::BlackAndWhite { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| actions::apply_studio_transform(svc_bw.clone(), state, current_rot, FilterPreset::BlackAndWhite),
                            "B&W"
                        }
                    }
                    if let Some(ref ai_rep) = session.last_ai_report {
                        div {
                            style: "font-size:11px; color:#5A5A5A; text-align:center; padding:2px 8px; flex-shrink:0;",
                            if ai_rep.ai_applied {
                                "Offline ONNX active ({ai_rep.elapsed_ms} ms)"
                            } else {
                                "Crisp Fallback ({ai_rep.elapsed_ms} ms) — Install Core AI in Settings for neural sharpen"
                            }
                        }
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
                    div { style: "display:flex; align-items:center; gap:8px;",
                        button {
                            class: "btn-outline",
                            onclick: move |_| {
                                let export_doc = state.read().ocr_session.document_id.clone();
                                state.write().open_save_path_modal_with_format(
                                    "resultWindow",
                                    export_doc,
                                    "Scan_Document.pdf",
                                    ExportFormat::PdfMatchPhoto,
                                );
                            },
                            "{strings.export_pdf}"
                        }
                        button {
                            class: "btn-neutral",
                            style: "height:36px; min-height:36px; max-height:36px;",
                            onclick: move |_| {
                                let export_doc = state.read().ocr_session.document_id.clone();
                                state.write().open_save_path_modal_with_format(
                                    "resultWindow",
                                    export_doc,
                                    "Scan_Image.jpg",
                                    ExportFormat::ImageJpg,
                                );
                            },
                            "Save JPG"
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
}
