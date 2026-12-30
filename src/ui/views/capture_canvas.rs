//! Screen Capture & Region Selection Canvas matching `clip.html` + `draw.js` wired to live cropping.

use std::sync::Arc;

use dioxus::prelude::*;

use crate::services::image_pipeline::PureRustImageProcessor;
use crate::services::AppServices;
use crate::state::{AppRoute, AppState, ViewportMode};
use crate::ui::actions;
use crate::ui::icons::{IconArrowLeft, IconCheck, IconCloseRed};

/// Interactive region crop canvas with `#19BCAA` 2px selection border and `#F5F5F5` toolbar.
#[component]
pub fn CaptureCanvasView(mut state: Signal<AppState>) -> Element {
    let services = use_context::<Arc<AppServices>>();
    let snapshot = state.read().clone();
    let sel = snapshot.ocr_session.selection.clone();
    let has_valid_rect = sel.is_valid_selection();
    let capture_url = snapshot.ocr_session.capture_preview_url.clone();
    let capture_bytes = snapshot.ocr_session.capture_source_png.clone();
    let strings = snapshot.strings();
    let is_mobile =
        cfg!(any(target_os = "android", target_os = "ios")) || snapshot.viewport == ViewportMode::Mobile;

    let rect_style = format!(
        "left: {:.0}px; top: {:.0}px; width: {:.0}px; height: {:.0}px;",
        sel.x, sel.y, sel.width, sel.height
    );
    let badge_top = (sel.y - 26.0).max(8.0);
    let badge_style = format!("left: {:.0}px; top: {:.0}px;", sel.x, badge_top);
    let toolbar_left = (sel.x + sel.width - 108.0).max(8.0);
    let toolbar_top = if sel.y + sel.height > 390.0 {
        (sel.y + sel.height - 52.0).max(8.0)
    } else {
        sel.y + sel.height + 10.0
    };
    let toolbar_style = format!("left: {:.0}px; top: {:.0}px;", toolbar_left, toolbar_top);
    let dim_text = format!("{}*{}", sel.width.round() as u32, sel.height.round() as u32);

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
                    span { style: "font-size:15px; font-weight:700; color:#1F2329;", "{strings.ocr_screenshot}" }
                    span {}
                }
            }
        div {
            class: "capture-stage",
            onmousedown: move |ev| {
                let coords = ev.data().element_coordinates();
                let mut st = state.write();
                st.ocr_session.selection.start_x = coords.x;
                st.ocr_session.selection.start_y = coords.y;
                st.ocr_session.selection.x = coords.x;
                st.ocr_session.selection.y = coords.y;
                st.ocr_session.selection.width = 0.0;
                st.ocr_session.selection.height = 0.0;
                st.ocr_session.selection.drawing = true;
            },
            onmousemove: move |ev| {
                let is_drawing = state.read().ocr_session.selection.drawing;
                if is_drawing {
                    let coords = ev.data().element_coordinates();
                    state.write().ocr_session.selection.update_drag(coords.x, coords.y);
                }
            },
            onmouseup: move |_| {
                state.write().ocr_session.selection.drawing = false;
            },

            if let Some(ref bg_url) = capture_url {
                img {
                    src: "{bg_url}",
                    style: "position:absolute; inset:0; width:100%; height:100%; object-fit:contain; pointer-events:none;"
                }
            } else {
                div { class: "capture-bg-mock",
                    h3 { style: "color:#212121; font-size:18px;", "Capture Region (Drag anywhere > 3x3 px to crop)" }
                }
            }

            div { class: "capture-mask" }

            if has_valid_rect {
                div { class: "capture-rect", style: "{rect_style}" }
                div { class: "capture-size-info", style: "{badge_style}", "{dim_text}" }
                div { class: "capture-toolbar", style: "{toolbar_style}",
                    button {
                        class: "capture-tool-btn",
                        title: "Cancel (Esc)",
                        onclick: move |ev| {
                            ev.stop_propagation();
                            let mut st = state.write();
                            st.ocr_session.selection = Default::default();
                            st.navigate(AppRoute::HomeLauncher);
                        },
                        IconCloseRed {}
                    }
                    button {
                        class: "capture-tool-btn",
                        title: "Confirm Selection",
                        onclick: move |ev| {
                            ev.stop_propagation();
                            let rect = state.read().ocr_session.selection.clone();
                            let source = capture_bytes.clone().unwrap_or_else(|| {
                                PureRustImageProcessor::generate_sample_scan_png(780, 440)
                                    .unwrap_or_default()
                            });
                            actions::confirm_capture_crop(
                                services.clone(),
                                state,
                                source,
                                rect,
                            );
                        },
                        IconCheck {}
                    }
                }
            }
        }
        }
    }
}
