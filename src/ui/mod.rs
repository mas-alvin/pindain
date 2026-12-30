//! Root Dioxus UI component uniting Desktop/Web parity (Linux & Windows) and Mobile UI parity.

pub mod actions;
pub mod components;
pub mod icons;
pub mod theme;
pub mod views;

use std::sync::Arc;

use dioxus::prelude::*;

use crate::models::LocaleId;
use crate::services::{create_platform_host, AppServices, StorageRepository};
use crate::state::{AppRoute, ViewportMode};
use crate::ui::components::{CopyToastPill, ErrorToastBanner, ModalOverlay, Topbar};
use crate::ui::icons::{
    IconCameraWhite, IconNavFiles, IconNavHome, IconNavMe, IconNavOcr, IconNavTools,
};

const TOKENS_CSS: &str = include_str!("../../assets/styles/tokens.css");
const APP_CSS: &str = include_str!("../../assets/styles/app.css");

/// Root Dioxus application component shared across Linux, Windows, macOS, Android, and iOS.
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
                    div { style: "padding:32px; max-width:560px; margin:auto; background:#FFDEDE; border:1px solid #FFC3C3; border-radius:8px; color:#FF6F6F;",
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
    let is_native_mobile = cfg!(any(target_os = "android", target_os = "ios"));
    let is_mobile_vp = is_native_mobile || current_state.viewport == ViewportMode::Mobile;
    let is_id = current_state.settings.locale == LocaleId::IdId;

    let shell_class = match (is_native_mobile, current_state.viewport) {
        (true, _) => "app-shell viewport-mobile is-native-mobile",
        (false, ViewportMode::Expanded1280) => "app-shell",
        (false, ViewportMode::Compact520) => "app-shell viewport-compact",
        (false, ViewportMode::Mobile) => "app-shell viewport-mobile",
    };

    let show_mobile_fab = matches!(
        current_state.route,
        AppRoute::Workspace | AppRoute::Folders | AppRoute::Tools
    );

    let services_kb = services.clone();
    let services_cta = services.clone();
    let services_clip = services.clone();
    let services_fab = services.clone();
    let services_lang_hostbar = services.clone();

    rsx! {
        style { "{TOKENS_CSS}\n{APP_CSS}" }
        div { class: "app-frame",
            if !is_native_mobile && current_state.viewport == ViewportMode::Mobile {
                div { class: "mobile-preview-hostbar",
                    span { style: "font-weight:600; color:#1F2329;", "Pindain Mobile View" }
                    div { style: "display:flex; align-items:center; gap:6px;",
                        button {
                            class: "locale-chip",
                            onclick: move |_| {
                                let mut st = state.write();
                                let next = if st.settings.locale == LocaleId::IdId {
                                    LocaleId::EnUs
                                } else {
                                    LocaleId::IdId
                                };
                                st.set_locale(next);
                                let _ = services_lang_hostbar.storage.save_settings(&st.settings);
                            },
                            if is_id { "ID" } else { "EN" }
                        }
                        div { class: "viewport-pill-group",
                            button {
                                class: "viewport-pill",
                                onclick: move |_| state.write().viewport = ViewportMode::Expanded1280,
                                "Desktop"
                            }
                            button {
                                class: "viewport-pill",
                                onclick: move |_| state.write().viewport = ViewportMode::Compact520,
                                "520px"
                            }
                            button {
                                class: "viewport-pill active",
                                onclick: move |_| state.write().viewport = ViewportMode::Mobile,
                                "Mobile"
                            }
                        }
                    }
                }
            }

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
                        div { style: "display:flex; flex-direction:column; gap:12px;",
                            div { class: "sidebar-cta-group",
                                button {
                                    class: "sidebar-cta-primary",
                                    onclick: move |_| actions::import_local_image_via_picker(services_cta.clone(), state),
                                    "+ {strings.scan_action} / {strings.import_image}"
                                }
                                button {
                                    class: "sidebar-cta-secondary",
                                    onclick: move |_| actions::start_capture_session(services_clip.clone(), state),
                                    "{strings.ocr_screenshot}"
                                }
                            }

                            div { class: "nav-section",
                                div { class: "nav-section-title", "Workspace" }
                                button {
                                    class: if current_state.route == AppRoute::Workspace { "nav-item active" } else { "nav-item" },
                                    onclick: move |_| state.write().navigate(AppRoute::Workspace),
                                    IconNavHome { active: current_state.route == AppRoute::Workspace }
                                    span { "{strings.tab_home}" }
                                }
                                button {
                                    class: if current_state.route == AppRoute::Folders { "nav-item active" } else { "nav-item" },
                                    onclick: move |_| state.write().navigate(AppRoute::Folders),
                                    IconNavFiles { active: current_state.route == AppRoute::Folders }
                                    span { "{strings.my_files}" }
                                }
                                button {
                                    class: if current_state.route == AppRoute::Tools { "nav-item active" } else { "nav-item" },
                                    onclick: move |_| state.write().navigate(AppRoute::Tools),
                                    IconNavTools { active: current_state.route == AppRoute::Tools }
                                    span { "{strings.pdf_tools}" }
                                }

                                div { class: "nav-section-title", "Studio & OCR" }
                                button {
                                    class: if current_state.route == AppRoute::HomeLauncher { "nav-item active" } else { "nav-item" },
                                    onclick: move |_| state.write().navigate(AppRoute::HomeLauncher),
                                    IconNavOcr { active: current_state.route == AppRoute::HomeLauncher }
                                    span { "{strings.nav_quick_ocr}" }
                                }
                                button {
                                    class: if current_state.route == AppRoute::ResultStudio { "nav-item active" } else { "nav-item" },
                                    onclick: move |_| state.write().navigate(AppRoute::ResultStudio),
                                    IconNavOcr { active: current_state.route == AppRoute::ResultStudio }
                                    span { "{strings.ocr_result_title}" }
                                }
                                button {
                                    class: if current_state.route == AppRoute::Settings { "nav-item active" } else { "nav-item" },
                                    onclick: move |_| state.write().navigate(AppRoute::Settings),
                                    IconNavMe { active: current_state.route == AppRoute::Settings }
                                    span { "{strings.nav_settings}" }
                                }
                            }
                        }

                        div { class: "quota-card",
                            span { class: "quota-tier",
                                if current_state.settings.offline_mode { "Offline Local-First" } else { "Connected API" }
                            }
                            span { class: "quota-count",
                                "Docs: {current_state.documents.len()} · OCR: {current_state.quota.ocr_balance}"
                            }
                        }
                    }

                    main { class: "main-stage",
                        {views::render_active_view(state)}
                    }
                }

                if is_mobile_vp && show_mobile_fab {
                    button {
                        class: "mobile-fab",
                        title: "{strings.scan_action}",
                        onclick: move |_| actions::import_local_image_via_picker(services_fab.clone(), state),
                        IconCameraWhite {}
                    }
                }

                nav { class: "bottom-nav",
                    button {
                        class: if current_state.route == AppRoute::Workspace { "bottom-nav-tab active" } else { "bottom-nav-tab" },
                        onclick: move |_| state.write().navigate(AppRoute::Workspace),
                        IconNavHome { active: current_state.route == AppRoute::Workspace }
                        span { "{strings.tab_home}" }
                    }
                    button {
                        class: if current_state.route == AppRoute::Folders { "bottom-nav-tab active" } else { "bottom-nav-tab" },
                        onclick: move |_| state.write().navigate(AppRoute::Folders),
                        IconNavFiles { active: current_state.route == AppRoute::Folders }
                        span { "{strings.tab_files}" }
                    }
                    button {
                        class: if current_state.route == AppRoute::Tools { "bottom-nav-tab active" } else { "bottom-nav-tab" },
                        onclick: move |_| state.write().navigate(AppRoute::Tools),
                        IconNavTools { active: current_state.route == AppRoute::Tools }
                        span { "{strings.tab_tools}" }
                    }
                    button {
                        class: if current_state.route == AppRoute::Settings { "bottom-nav-tab active" } else { "bottom-nav-tab" },
                        onclick: move |_| state.write().navigate(AppRoute::Settings),
                        span { class: "bottom-nav-badge", "Free" }
                        IconNavMe { active: current_state.route == AppRoute::Settings }
                        span { "{strings.tab_me}" }
                    }
                }

                ErrorToastBanner { state }
                CopyToastPill { state }
                ModalOverlay { state }
            }
        }
    }
}
