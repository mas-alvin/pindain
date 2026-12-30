//! Root Dioxus UI component, clean-room SVG assets, chrome components, and screen views.

pub mod components;
pub mod icons;
pub mod theme;
pub mod views;

use dioxus::prelude::*;

use crate::models::ClipType;
use crate::services::create_platform_host;
use crate::state::{AppRoute, AppState, ViewportMode};
use crate::ui::components::{CopyToastPill, ErrorToastBanner, ModalOverlay, Topbar};

const TOKENS_CSS: &str = include_str!("../../assets/styles/tokens.css");
const APP_CSS: &str = include_str!("../../assets/styles/app.css");

/// Root Dioxus application component shared across Desktop (`1280px`/`520px`) and Mobile (`Android`/`iOS`).
#[component]
pub fn AppRoot() -> Element {
    let mut state = use_signal(|| {
        let host = create_platform_host();
        AppState::seeded_mock(host.kind().is_mobile())
    });

    let current_state = state.read().clone();
    let strings = current_state.strings();
    let shell_class = match current_state.viewport {
        ViewportMode::Expanded1280 => "app-shell",
        ViewportMode::Compact520 => "app-shell viewport-compact",
        ViewportMode::Mobile => "app-shell viewport-mobile",
    };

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

                    let mut st = state.write();
                    if key == Key::Escape {
                        if st.dialog_locked {
                            st.close_modal();
                        } else if st.route == AppRoute::CaptureCanvas {
                            st.ocr_session.selection = Default::default();
                            st.navigate(AppRoute::HomeLauncher);
                        }
                        return;
                    }

                    // Match tray.js: block CmdOrCtrl+1/2 while a modal dialog lock is active.
                    if st.dialog_locked || !ctrl_or_cmd {
                        return;
                    }
                    match key {
                        Key::Character(ref ch) if ch == "1" => {
                            st.ocr_session.clip_type = ClipType::Screenshot;
                            st.navigate(AppRoute::CaptureCanvas);
                        }
                        Key::Character(ref ch) if ch == "2" => {
                            st.ocr_session.clip_type = ClipType::LocalFile;
                            st.navigate(AppRoute::HomeLauncher);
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
                                onclick: move |_| state.write().navigate(AppRoute::CaptureCanvas),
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
                            span { class: "quota-tier", "Clean-Room Local" }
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
