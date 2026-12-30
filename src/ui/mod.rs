//! Root Dioxus UI component, clean-room SVG assets, actions, chrome components, and screen views.

pub mod actions;
pub mod components;
pub mod icons;
pub mod theme;
pub mod views;

use std::sync::Arc;

use dioxus::prelude::*;

use crate::services::{create_platform_host, AppServices};
use crate::state::{AppRoute, ViewportMode};
use crate::ui::components::{CopyToastPill, ErrorToastBanner, ModalOverlay, Topbar};

const TOKENS_CSS: &str = include_str!("../../assets/styles/tokens.css");
const APP_CSS: &str = include_str!("../../assets/styles/app.css");

/// Root Dioxus application component shared across Desktop (`1280px`/`520px`) and Mobile (`Android`/`iOS`).
#[component]
pub fn AppRoot() -> Element {
    let boot = use_hook(|| match AppServices::bootstrap() {
        Ok((svc, st)) => Ok((Arc::new(svc), st)),
        Err(first_err) => {
            let fallback_host: Arc<dyn crate::services::PlatformHost> =
                Arc::from(create_platform_host());
            let fallback_dir = std::env::temp_dir().join("pindain_fallback");
            match AppServices::bootstrap_with_host_and_dir(fallback_host, fallback_dir) {
                Ok((svc, st)) => Ok((Arc::new(svc), st)),
                Err(second_err) => Err(format!("{first_err}; fallback failed: {second_err}")),
            }
        }
    });

    let (services, initial_state) = match boot {
        Ok(pair) => pair,
        Err(err_msg) => {
            return rsx! {
                style { "{TOKENS_CSS}\n{APP_CSS}" }
                div { class: "app-frame",
                    div { style: "padding:32px; max-width:560px; margin:auto; background:#FFDEDE; border:1px solid #FFC3C3; border-radius:4px; color:#FF6F6F;",
                        h2 { style: "font-size:18px; margin-bottom:8px;", "Initialization Error" }
                        p { style: "font-size:14px;", "{err_msg}" }
                    }
                }
            };
        }
    };

    provide_context(services.clone());
    let mut state = use_signal(move || initial_state);

    let current_state = state.read().clone();
    let strings = current_state.strings();
    let shell_class = match current_state.viewport {
        ViewportMode::Expanded1280 => "app-shell",
        ViewportMode::Compact520 => "app-shell viewport-compact",
        ViewportMode::Mobile => "app-shell viewport-mobile",
    };

    let services_kb = services.clone();

    rsx! {
        style { "{TOKENS_CSS}\n{APP_CSS}" }
        div { class: "app-frame",
            div {
                class: "{shell_class}",
                tabindex: "0",
                onkeydown: move |ev| {
                    let data = ev.data();
                    let mods = data.modifiers();
                    let ctrl_or_cmd = mods.ctrl() || mods.meta();
                    let key = data.key();

                    if key == Key::Escape {
                        let mut st = state.write();
                        if st.dialog_locked {
                            st.close_modal();
                        } else if st.route == AppRoute::CaptureCanvas {
                            st.ocr_session.selection = Default::default();
                            st.navigate(AppRoute::HomeLauncher);
                        }
                        return;
                    }

                    // Match tray.js: block CmdOrCtrl+1/2 while a modal dialog lock is active.
                    if state.read().dialog_locked || !ctrl_or_cmd {
                        return;
                    }
                    match key {
                        Key::Character(ref ch) if ch == "1" => {
                            actions::start_capture_session(services_kb.clone(), state);
                        }
                        Key::Character(ref ch) if ch == "2" => {
                            actions::import_local_image_via_picker(services_kb.clone(), state);
                        }
                        _ => {}
                    }
                },

                Topbar { state }

                div { class: "shell-body",
                    nav { class: "sidebar",
                        div { class: "nav-section",
                            div { class: "nav-section-title", "Workspace" }
                            button {
                                class: if current_state.route == AppRoute::Workspace { "nav-item active" } else { "nav-item" },
                                onclick: move |_| state.write().navigate(AppRoute::Workspace),
                                "{strings.nav_recent}"
                            }
                            button {
                                class: if current_state.route == AppRoute::Folders { "nav-item active" } else { "nav-item" },
                                onclick: move |_| state.write().navigate(AppRoute::Folders),
                                "{strings.nav_folders}"
                            }
                            div { class: "nav-section-title", "OCR & Capture" }
                            button {
                                class: if current_state.route == AppRoute::HomeLauncher { "nav-item active" } else { "nav-item" },
                                onclick: move |_| state.write().navigate(AppRoute::HomeLauncher),
                                "{strings.nav_quick_ocr}"
                            }
                            button {
                                class: if current_state.route == AppRoute::CaptureCanvas { "nav-item active" } else { "nav-item" },
                                onclick: move |_| actions::start_capture_session(services.clone(), state),
                                "{strings.ocr_screenshot}"
                            }
                            button {
                                class: if current_state.route == AppRoute::ResultStudio { "nav-item active" } else { "nav-item" },
                                onclick: move |_| state.write().navigate(AppRoute::ResultStudio),
                                "{strings.ocr_result_title}"
                            }
                            div { class: "nav-section-title", "System" }
                            button {
                                class: if current_state.route == AppRoute::Settings { "nav-item active" } else { "nav-item" },
                                onclick: move |_| state.write().navigate(AppRoute::Settings),
                                "{strings.nav_settings}"
                            }
                        }

                        div { class: "quota-card",
                            span { class: "quota-tier",
                                if current_state.settings.offline_mode { "Offline Local-First" } else { "Connected API" }
                            }
                            span { class: "quota-count",
                                "OCR Balance: {current_state.quota.ocr_balance}"
                            }
                            span { class: "quota-count",
                                "Docs: {current_state.documents.len()}"
                            }
                        }
                    }

                    main { class: "main-stage",
                        {views::render_active_view(state)}
                    }
                }

                nav { class: "bottom-nav",
                    button {
                        class: if current_state.route == AppRoute::Workspace { "nav-item active" } else { "nav-item" },
                        onclick: move |_| state.write().navigate(AppRoute::Workspace),
                        "{strings.nav_recent}"
                    }
                    button {
                        class: if current_state.route == AppRoute::Folders { "nav-item active" } else { "nav-item" },
                        onclick: move |_| state.write().navigate(AppRoute::Folders),
                        "{strings.nav_folders}"
                    }
                    button {
                        class: if current_state.route == AppRoute::HomeLauncher { "nav-item active" } else { "nav-item" },
                        onclick: move |_| state.write().navigate(AppRoute::HomeLauncher),
                        "{strings.nav_quick_ocr}"
                    }
                    button {
                        class: if current_state.route == AppRoute::Settings { "nav-item active" } else { "nav-item" },
                        onclick: move |_| state.write().navigate(AppRoute::Settings),
                        "{strings.nav_settings}"
                    }
                }

                ErrorToastBanner { state }
                CopyToastPill { state }
                ModalOverlay { state }
            }
        }
    }
}
