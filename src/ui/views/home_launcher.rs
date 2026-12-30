//! Home Quick-OCR Launcher matching `src/components/home/index.html` wired to live pickers & drag-drop.

use std::sync::Arc;

use dioxus::core::spawn_forever;
use dioxus::prelude::*;

use crate::services::AppServices;
use crate::state::{AppRoute, AppState, ViewportMode};
use crate::ui::actions;
use crate::ui::icons::{HeroScannerIllustration, IconArrowLeft};

/// Home Quick-OCR view with illustration, 2 primary buttons, and live drag-and-drop overlay.
#[component]
pub fn HomeLauncherView(mut state: Signal<AppState>) -> Element {
    let services = use_context::<Arc<AppServices>>();
    let snapshot = state.read();
    let strings = snapshot.strings();
    let drag_active = snapshot.drag_over_active;
    let is_mobile =
        cfg!(any(target_os = "android", target_os = "ios")) || snapshot.viewport == ViewportMode::Mobile;

    let shortcut_label = if cfg!(target_os = "macos") {
        "Command+1"
    } else {
        "Ctrl+1"
    };

    let svc_clip = services.clone();
    let svc_upload = services.clone();
    let svc_drop = services.clone();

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
                    span { style: "font-size:15px; font-weight:700; color:#1F2329;", "{strings.nav_quick_ocr}" }
                    span {}
                }
            }
        div {
            class: "home-stage",
            ondragover: move |ev| {
                ev.prevent_default();
                state.write().drag_over_active = true;
            },
            ondragleave: move |_| {
                state.write().drag_over_active = false;
            },
            ondrop: move |ev| {
                ev.prevent_default();
                state.write().drag_over_active = false;
                let files = ev.data_transfer().files();
                if let Some(first) = files.into_iter().next() {
                    let path = first.path();
                    let svc = svc_drop.clone();
                    spawn_forever(async move {
                        actions::import_path_and_run_ocr(svc, state, path).await;
                    });
                }
            },

            div { class: if drag_active { "home-main dimmed" } else { "home-main" },
                div { class: "home-hero-box",
                    HeroScannerIllustration {}
                }
                div { class: "home-tip", "{strings.ocr_home_tip}" }
                div { class: "home-btn-row",
                    button {
                        class: "home-btn home-btn-clip",
                        onclick: move |_| {
                            actions::start_capture_session(svc_clip.clone(), state);
                        },
                        span { class: "home-btn-line1", "{strings.ocr_screenshot}" }
                        span { class: "home-btn-line2", "{shortcut_label}" }
                    }
                    button {
                        class: "home-btn home-btn-upload",
                        onclick: move |_| {
                            actions::import_local_image_via_picker(svc_upload.clone(), state);
                        },
                        "{strings.ocr_local_image}"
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
}
