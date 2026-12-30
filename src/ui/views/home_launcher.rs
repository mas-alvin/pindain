//! Home Quick-OCR Launcher matching `src/components/home/index.html`.

use dioxus::prelude::*;

use crate::models::{ClipType, FilterPreset, ToastKind};
use crate::state::{AppRoute, AppState, ToastBanner};
use crate::ui::icons::HeroScannerIllustration;

/// Home Quick-OCR view with illustration, 2 primary buttons, and drag-and-drop overlay.
#[component]
pub fn HomeLauncherView(mut state: Signal<AppState>) -> Element {
    let snapshot = state.read();
    let strings = snapshot.strings();
    let drag_active = snapshot.drag_over_active;

    let shortcut_label = if cfg!(target_os = "macos") {
        "Command+1"
    } else {
        "Ctrl+1"
    };

    rsx! {
        div { class: "home-stage",
            div { class: if drag_active { "home-main dimmed" } else { "home-main" },
                div { class: "home-hero-box",
                    HeroScannerIllustration {}
                }
                div { class: "home-tip", "{strings.ocr_home_tip}" }
                div { class: "home-btn-row",
                    button {
                        class: "home-btn home-btn-clip",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ocr_session.clip_type = ClipType::Screenshot;
                            st.navigate(AppRoute::CaptureCanvas);
                        },
                        span { class: "home-btn-line1", "{strings.ocr_screenshot}" }
                        span { class: "home-btn-line2", "{shortcut_label}" }
                    }
                    button {
                        class: "home-btn home-btn-upload",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.ocr_session.clip_type = ClipType::LocalFile;
                            st.ocr_session.filter = FilterPreset::AutoEnhance;
                            st.ocr_session.editable_text = "Sample imported local image OCR text.\nParagraph 1: Invoice Total $128.00\nParagraph 2: Clean-room Rust pipeline ready.".to_string();
                            st.navigate(AppRoute::ResultStudio);
                        },
                        "{strings.ocr_local_image}"
                    }
                }
                div { style: "margin-top:20px; display:flex; justify-content:center; gap:10px;",
                    button {
                        class: "btn-neutral",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.drag_over_active = !st.drag_over_active;
                        },
                        "Toggle Drag-Drop Overlay"
                    }
                    button {
                        class: "btn-neutral",
                        onclick: move |_| {
                            let mut st = state.write();
                            let s = st.strings();
                            st.toast = Some(ToastBanner {
                                kind: ToastKind::Error,
                                title: s.notice.to_string(),
                                message: s.upload_format_limit.to_string(),
                            });
                        },
                        "Test Format Error Toast"
                    }
                }
            }

            if drag_active {
                div {
                    class: "drag-area",
                    onclick: move |_| state.write().drag_over_active = false,
                    "{strings.ocr_drag_area}"
                }
            }
        }
    }
}
