//! Screen Capture & Region Selection Canvas matching `clip.html` + `draw.js`.

use dioxus::prelude::*;

use crate::models::ClipType;
use crate::state::{AppRoute, AppState};
use crate::ui::icons::{IconCheck, IconCloseRed};

/// Interactive region crop canvas with `#19BCAA` 2px selection border and `#F5F5F5` toolbar.
#[component]
pub fn CaptureCanvasView(mut state: Signal<AppState>) -> Element {
    let snapshot = state.read().clone();
    let sel = snapshot.ocr_session.selection.clone();
    let has_valid_rect = sel.is_valid_selection();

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

            // Sample desktop background content behind scrim
            div { class: "capture-bg-mock",
                h3 { style: "color:#212121; font-size:18px;", "Capture Region Preview (Drag anywhere to select > 3x3 px)" }
                div { style: "padding:18px; background:#FFFFFF; border:1px solid #CCCCCC; border-radius:4px; max-width:540px;",
                    p { style: "font-size:14px; color:#212121; margin-bottom:8px;", "Receipt #INV-2026-884" }
                    p { style: "font-size:13px; color:#5A5A5A;", "Date: 2026-12-30 | Amount: $149.00 | Status: Verified" }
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
                            let mut st = state.write();
                            st.ocr_session.clip_type = ClipType::Screenshot;
                            let w = st.ocr_session.selection.width.round() as u32;
                            let h = st.ocr_session.selection.height.round() as u32;
                            st.ocr_session.editable_text = format!(
                                "Captured region ({w}x{h} px)\nReceipt #INV-2026-884\nDate: 2026-12-30 | Amount: $149.00"
                            );
                            st.navigate(AppRoute::ResultStudio);
                        },
                        IconCheck {}
                    }
                }
            }
        }
    }
}
