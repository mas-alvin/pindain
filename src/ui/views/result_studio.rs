//! Split-View OCR & Enhancement Studio matching `resultWindow.html`
//! wired to 4-corner paper crop, local color-preserving Word-clean scan filters, offline OCR, SQLite, clipboard, and exports.

use std::sync::Arc;

use dioxus::prelude::*;

use crate::models::{ExportFormat, FilterPreset, NormalizedPoint, QuadPoints};
use crate::services::{AppServices, StorageRepository};
use crate::state::{AppRoute, AppState, ViewportMode};
use crate::ui::actions;
use crate::ui::icons::IconArrowLeft;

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

fn filter_display_label(filter: FilterPreset) -> (&'static str, &'static str) {
    match filter {
        FilterPreset::Original => ("Original", "Asli Berwarna"),
        FilterPreset::MagicColor => ("Magic Color", "Warna Bersih Word"),
        FilterPreset::AiMagicPro => ("Magic Pro", "AI Warna Bersih"),
        FilterPreset::AutoEnhance => ("Enhance", "Kontras Cerah"),
        FilterPreset::CamScannerCrisp => ("Crisp Gray", "Abu-Abu Tajam"),
        FilterPreset::Grayscale => ("Grayscale", "Skala Abu-Abu"),
        FilterPreset::BlackAndWhite => ("B&W", "Hitam Putih"),
    }
}

#[component]
fn AnimatedScanRing(deg: u64, size: u32) -> Element {
    rsx! {
        div {
            style: "width:{size}px; height:{size}px; display:flex; align-items:center; justify-content:center; transform:rotate({deg}deg); flex-shrink:0;",
            svg {
                width: "{size}",
                height: "{size}",
                view_box: "0 0 56 56",
                fill: "none",
                circle { cx: "28", cy: "28", r: "22", stroke: "#E6F8F4", stroke_width: "5" }
                path {
                    d: "M28 6A22 22 0 0 1 50 28",
                    stroke: "#00B589",
                    stroke_width: "5",
                    stroke_linecap: "round"
                }
                circle { cx: "28", cy: "28", r: "7", fill: "#00B589", opacity: "0.22" }
            }
        }
    }
}

/// Split-view left image/crop preview (`#F5F6F7`) + right structured OCR/Word studio (`#FFFFFF`).
#[component]
pub fn ResultStudioView(mut state: Signal<AppState>) -> Element {
    let services = use_context::<Arc<AppServices>>();

    // Live frame ticker running smoothly (~22 FPS) only while scanning / downloading so Blitz & WebView animate laser beams and spinners reliably.
    let mut scan_tick = use_signal(|| 0_u64);
    use_hook(move || {
        spawn(async move {
            loop {
                let busy = {
                    let st = state.read();
                    st.ocr_session.is_loading || st.ai_status.runtime_downloading
                };
                if busy {
                    scan_tick += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(45)).await;
                } else {
                    tokio::time::sleep(std::time::Duration::from_millis(160)).await;
                }
            }
        });
    });

    let tick = *scan_tick.read();
    let spin_deg = (tick * 16) % 360;
    let half_phase = (tick % 40) as f64 / 20.0;
    let beam_pct = 6.0 + (if half_phase <= 1.0 { half_phase } else { 2.0 - half_phase }) * 86.0;
    let dots = match (tick / 6) % 4 {
        0 => "",
        1 => ".",
        2 => "..",
        _ => "...",
    };

    let snapshot = state.read().clone();
    let strings = snapshot.strings();
    let session = snapshot.ocr_session.clone();
    let ai_status = snapshot.ai_status.clone();

    let active_doc_id = session.document_id.clone();
    let active_doc_title = active_doc_id
        .as_ref()
        .and_then(|id| snapshot.documents.iter().find(|d| &d.id == id))
        .map(|d| d.title.clone())
        .unwrap_or_else(|| "Scan_Document".to_string());
    let active_page_id = session.page_id.clone();
    let current_rot = session.rotation_deg;
    let current_filter = session.filter;
    let current_quad = session.crop_quad;
    let is_crop_mode = session.crop_editing;
    let current_text = session.editable_text.clone();
    let is_mobile =
        cfg!(any(target_os = "android", target_os = "ios")) || snapshot.viewport == ViewportMode::Mobile;

    let (filter_name, color_mode_tag) = filter_display_label(current_filter);
    let (disp_w, disp_h) = if session.processed_dimensions.0 > 0 {
        session.processed_dimensions
    } else {
        session.orig_dimensions
    };
    let line_count = current_text.lines().filter(|l| !l.trim().is_empty()).count();
    let word_count = current_text.split_whitespace().count();
    let ocr_ready_now = !snapshot.settings.offline_mode || ai_status.is_offline_ocr_ready();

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
    let svc_ocr_hdr = services.clone();
    let svc_ocr_card = services.clone();
    let export_stem_mob = active_doc_title.clone();
    let export_stem = active_doc_title.clone();
    let export_stem_docx = active_doc_title.clone();
    let export_stem_jpg = active_doc_title.clone();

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
                                &export_stem_mob,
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
                    div { class: "scan-stage-wrap",
                        if let Some(ref preview_url) = session.preview_data_url {
                            div { class: "scan-paper-frame",
                                img {
                                    src: "{preview_url}",
                                    style: "max-width:100%; max-height:100%; object-fit:contain; display:block; background:#FFFFFF;"
                                }
                                if session.is_loading {
                                    div { class: "scan-active-overlay",
                                        div {
                                            class: "scan-laser-line",
                                            style: "top:{beam_pct:.1}%;",
                                        }
                                        div { class: "scan-loading-pill",
                                            AnimatedScanRing { deg: spin_deg, size: 28 }
                                            span { style: "font-size:12px; font-weight:600; color:#FFFFFF;",
                                                "Memindai & Merapikan{dots}"
                                            }
                                        }
                                    }
                                }
                            }
                        } else if session.is_loading {
                            div { class: "scan-skeleton-sheet",
                                div { class: "scan-skeleton-line", style: "width:48%; height:14px; background:#D0E9E4;" }
                                div { class: "scan-skeleton-line", style: "width:90%;" }
                                div { class: "scan-skeleton-line", style: "width:84%;" }
                                div { class: "scan-skeleton-line", style: "width:92%;" }
                                div { class: "scan-skeleton-line", style: "width:76%;" }
                                div { class: "scan-skeleton-line", style: "width:88%;" }
                                div {
                                    class: "scan-laser-line",
                                    style: "top:{beam_pct:.1}%;",
                                }
                                div { style: "display:flex; flex-direction:column; align-items:center; gap:8px; margin-top:18px; z-index:3;",
                                    AnimatedScanRing { deg: spin_deg, size: 46 }
                                    span { style: "font-size:13px; font-weight:600; color:#0F766E;",
                                        "Memindai batas kertas & warna dokumen{dots}"
                                    }
                                }
                            }
                        } else {
                            div { class: "result-preview-card",
                                div { style: "font-size:13px; font-weight:600; color:#212121;", "No page loaded yet" }
                                p { style: "font-size:12px; color:#5A5A5A;", "Import a local image or capture a screen region to inspect and enhance it here." }
                            }
                        }
                    }

                    div { class: "result-left-controls",
                        button {
                            class: "btn-neutral",
                            onclick: move |_| {
                                let next_rot = (current_rot + 90) % 360;
                                actions::apply_studio_transform(svc_rot.clone(), state, next_rot, current_filter);
                            },
                            "Rotate ({current_rot}°)"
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
                            class: if current_filter == FilterPreset::MagicColor { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| actions::apply_studio_transform(svc_magic.clone(), state, current_rot, FilterPreset::MagicColor),
                            "Magic Color"
                        }
                        button {
                            class: if current_filter == FilterPreset::AiMagicPro { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| actions::click_magic_pro_filter(svc_magic_pro.clone(), state, current_rot),
                            "Magic Pro"
                        }
                        button {
                            class: if current_filter == FilterPreset::AutoEnhance { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| actions::apply_studio_transform(svc_enh.clone(), state, current_rot, FilterPreset::AutoEnhance),
                            "Enhance"
                        }
                        button {
                            class: if current_filter == FilterPreset::CamScannerCrisp { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| actions::apply_studio_transform(svc_crisp.clone(), state, current_rot, FilterPreset::CamScannerCrisp),
                            "Crisp Gray"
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
                                "Offline ONNX Color Word-Sharpen active ({ai_rep.elapsed_ms} ms)"
                            } else {
                                "Color Word-Clean Fallback ({ai_rep.elapsed_ms} ms) — Install Core AI in Settings for neural sharpen"
                            }
                        }
                    }
                }
            }

            div { class: "result-right",
                div { class: "result-doc-header",
                    div { style: "display:flex; flex-direction:column; gap:3px; min-width:0;",
                        div { style: "font-size:14px; font-weight:700; color:#1F2329; white-space:nowrap; overflow:hidden; text-overflow:ellipsis;",
                            "{active_doc_title}"
                        }
                        div { style: "display:flex; flex-wrap:wrap; align-items:center; gap:6px; font-size:11px; color:#646A73;",
                            span { class: "result-meta-pill", "{filter_name}" }
                            span { class: "result-meta-pill neutral", "{color_mode_tag}" }
                            if disp_w > 0 && disp_h > 0 {
                                span { "{disp_w} x {disp_h} px" }
                            }
                            if word_count > 0 {
                                span { "· {line_count} baris · {word_count} kata" }
                            }
                        }
                    }
                    button {
                        class: "btn-primary",
                        style: "height:30px; min-height:30px; padding:0 12px; font-size:12px; flex-shrink:0;",
                        disabled: session.is_loading || ai_status.runtime_downloading || active_doc_id.is_none(),
                        onclick: move |_| actions::run_or_install_studio_ocr(svc_ocr_hdr.clone(), state),
                        if ocr_ready_now { "Scan Teks (OCR)" } else { "Ekstrak Teks" }
                    }
                }

                if let Some(ref dl_label) = ai_status.active_download_label {
                    div { style: "margin:10px 18px 0; padding:10px 12px; border-radius:8px; background:#E6F8F3; color:#008765; font-size:12px; font-weight:600; display:flex; align-items:center; gap:8px;",
                        AnimatedScanRing { deg: spin_deg, size: 18 }
                        span { "{dl_label}" }
                    }
                } else if !ocr_ready_now && current_text.trim().is_empty() && !session.is_loading && active_doc_id.is_some() {
                    div { class: "result-ocr-cta-card",
                        div { style: "display:flex; flex-direction:column; gap:4px;",
                            span { style: "font-size:13px; font-weight:700; color:#1F2329;",
                                "Ekstraksi Teks & Word Otomatis (100% Offline)"
                            }
                            span { style: "font-size:12px; color:#646A73; line-height:1.45;",
                                "Aktifkan model OCR Indonesia & Inggris (~10 MB) untuk menyalin isi surat secara otomatis ke editor di bawah, atau langsung ekspor ke Word (.docx) / PDF."
                            }
                        }
                        button {
                            class: "btn-primary",
                            style: "height:32px; min-height:32px; padding:0 14px; font-size:12px; align-self:flex-start;",
                            onclick: move |_| actions::run_or_install_studio_ocr(svc_ocr_card.clone(), state),
                            "Pasang & Ekstrak Teks Sekarang"
                        }
                    }
                }

                div { class: "result-doc-sheet-wrap",
                    textarea {
                        class: "result-editor-area",
                        placeholder: "Hasil ekstraksi teks (OCR) akan muncul rapi seperti dokumen Word di sini. Anda juga dapat langsung mengedit teks atau mengekspor ke Word (.docx) / PDF.",
                        value: "{session.editable_text}",
                        oninput: move |ev| {
                            let txt = ev.value();
                            state.write().ocr_session.editable_text = txt.clone();
                            if let (Some(pid), Some(did)) = (&active_page_id, &active_doc_id) {
                                let _ = svc_save.storage.update_page_ocr_text(pid, did, &txt);
                            }
                        },
                    }
                }

                if session.is_loading {
                    div { class: "lottie-overlay",
                        AnimatedScanRing { deg: spin_deg, size: 52 }
                        span { style: "font-size:14px; font-weight:600; color:#1F2329;",
                            "Memindai & Merapikan Dokumen{dots}"
                        }
                        span { style: "font-size:12px; color:#646A73;",
                            "Meluruskan teks, membersihkan latar putih, dan mengekstrak teks"
                        }
                        div { class: "scan-progress-track",
                            div {
                                class: "scan-progress-fill",
                                style: "width:{beam_pct:.0}%;",
                            }
                        }
                    }
                }

                div { class: "result-footer",
                    div { style: "display:flex; align-items:center; flex-wrap:wrap; gap:8px;",
                        button {
                            class: "btn-outline",
                            onclick: move |_| {
                                let export_doc = state.read().ocr_session.document_id.clone();
                                state.write().open_save_path_modal_with_format(
                                    "resultWindow",
                                    export_doc,
                                    &export_stem,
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
                                    &export_stem_docx,
                                    ExportFormat::DocxDocument,
                                );
                            },
                            "Word (.docx)"
                        }
                        button {
                            class: "btn-neutral",
                            style: "height:36px; min-height:36px; max-height:36px;",
                            onclick: move |_| {
                                let export_doc = state.read().ocr_session.document_id.clone();
                                state.write().open_save_path_modal_with_format(
                                    "resultWindow",
                                    export_doc,
                                    &export_stem_jpg,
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
