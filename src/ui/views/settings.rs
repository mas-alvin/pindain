//! Application Settings / Mobile "Saya" profile & preferences view.

use std::sync::Arc;

use dioxus::prelude::*;

use crate::models::{ApiEndpointMap, ApiEnvironment, LocaleId};
use crate::services::{AppServices, StorageRepository};
use crate::state::{AppState, ModalState, ViewportMode};
use crate::ui::icons::{IconBrandLogoLarge, IconInfinityBadge};

/// Settings (`Pengaturan` on Desktop, `Saya` tab on Mobile).
#[component]
pub fn SettingsView(mut state: Signal<AppState>) -> Element {
    let services = use_context::<Arc<AppServices>>();
    let snapshot = state.read().clone();
    let strings = snapshot.strings();
    let locale_code = snapshot.settings.locale.code();
    let is_mobile =
        cfg!(any(target_os = "android", target_os = "ios")) || snapshot.viewport == ViewportMode::Mobile;

    let svc_loc = services.clone();
    let svc_btn_id = services.clone();
    let svc_btn_en = services.clone();
    let svc_off = services.clone();
    let svc_on = services.clone();
    let svc_test = services.clone();
    let svc_dir = services.clone();

    rsx! {
        div {
            class: "workspace-wrap",
            style: if is_mobile { "padding:16px 16px 88px; gap:12px;" } else { "" },
            h2 { style: "font-size:20px; font-weight:700; color:#1F2329;",
                if is_mobile { "{strings.tab_me}" } else { "{strings.nav_settings}" }
            }

            div { style: "display:flex; flex-direction:column; gap:12px; max-width:680px;",
                div { style: "padding:16px; border:1px solid #EFF1F4; border-radius:12px; background:#FFFFFF; display:flex; align-items:center; justify-content:space-between; gap:12px;",
                    div { style: "display:flex; align-items:center; gap:14px;",
                        IconBrandLogoLarge {}
                        div { style: "display:flex; flex-direction:column; gap:3px;",
                            div { style: "font-size:16px; font-weight:700; color:#1F2329;", "Pindain" }
                            div { style: "font-size:12px; color:#646A73;", "Smart Document Scanner · Local-First" }
                            div { style: "font-size:12px; color:#00B589; font-weight:600;",
                                "Docs: {snapshot.documents.len()} · OCR: {snapshot.quota.ocr_balance}"
                            }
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
                }

                div { style: "padding:16px; border:1px solid #EFF1F4; border-radius:12px; background:#FFFFFF; display:flex; flex-direction:column; gap:10px;",
                    label { style: "font-size:14px; font-weight:600; color:#1F2329;", "Language / Bahasa" }
                    div { style: "display:flex; flex-wrap:wrap; gap:8px;",
                        button {
                            class: if snapshot.settings.locale == LocaleId::IdId { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| {
                                let mut st = state.write();
                                st.set_locale(LocaleId::IdId);
                                let _ = svc_btn_id.storage.save_settings(&st.settings);
                            },
                            "Bahasa Indonesia"
                        }
                        button {
                            class: if snapshot.settings.locale == LocaleId::EnUs { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| {
                                let mut st = state.write();
                                st.set_locale(LocaleId::EnUs);
                                let _ = svc_btn_en.storage.save_settings(&st.settings);
                            },
                            "English"
                        }
                        select {
                            class: "sort-select",
                            value: "{locale_code}",
                            onchange: move |ev| {
                                let loc = LocaleId::from_code(&ev.value());
                                let mut st = state.write();
                                st.set_locale(loc);
                                let _ = svc_loc.storage.save_settings(&st.settings);
                            },
                            option { value: "id-id", "Bahasa Indonesia (id-id)" }
                            option { value: "en-us", "English (en-us)" }
                            option { value: "zh-cn", "简体中文 (zh-cn)" }
                            option { value: "zh-tw", "繁體中文 (zh-tw)" }
                        }
                    }
                }

                if !cfg!(any(target_os = "android", target_os = "ios")) {
                    div { style: "padding:16px; border:1px solid #EFF1F4; border-radius:12px; background:#FFFFFF; display:flex; flex-direction:column; gap:8px;",
                        label { style: "font-size:14px; font-weight:600; color:#1F2329;", "UI Mode Preview" }
                        div { style: "display:flex; flex-wrap:wrap; gap:8px;",
                            button {
                                class: if snapshot.viewport == ViewportMode::Expanded1280 { "btn-primary" } else { "btn-neutral" },
                                onclick: move |_| state.write().viewport = ViewportMode::Expanded1280,
                                "Desktop / Web"
                            }
                            button {
                                class: if snapshot.viewport == ViewportMode::Compact520 { "btn-primary" } else { "btn-neutral" },
                                onclick: move |_| state.write().viewport = ViewportMode::Compact520,
                                "Compact 520px"
                            }
                            button {
                                class: if snapshot.viewport == ViewportMode::Mobile { "btn-primary" } else { "btn-neutral" },
                                onclick: move |_| state.write().viewport = ViewportMode::Mobile,
                                "Mobile UI"
                            }
                        }
                    }
                }

                div { style: "padding:16px; border:1px solid #EFF1F4; border-radius:12px; background:#FFFFFF; display:flex; flex-direction:column; gap:8px;",
                    label { style: "font-size:14px; font-weight:600; color:#1F2329;", "{strings.download_to}" }
                    div { style: "display:flex; gap:8px; align-items:center;",
                        input {
                            class: "save-path-input",
                            r#type: "text",
                            value: "{snapshot.settings.save_path}",
                            readonly: true,
                        }
                        button {
                            class: "btn-neutral",
                            onclick: move |_| {
                                let svc = svc_dir.clone();
                                spawn(async move {
                                    if let Ok(Some(dir)) = svc.host.pick_export_directory().await {
                                        let mut st = state.write();
                                        st.settings.save_path = dir.to_string_lossy().into_owned();
                                        let _ = svc.storage.save_settings(&st.settings);
                                    }
                                });
                            },
                            "{strings.download_browse}"
                        }
                    }
                    p { style: "font-size:12px; color:#646A73;", "Device ID: {snapshot.settings.device_id}" }
                }

                div { style: "padding:16px; border:1px solid #EFF1F4; border-radius:12px; background:#FFFFFF; display:flex; flex-direction:column; gap:8px;",
                    label { style: "font-size:14px; font-weight:600; color:#1F2329;", "API Profile" }
                    div { style: "display:flex; flex-wrap:wrap; gap:8px;",
                        button {
                            class: if snapshot.settings.api_env == ApiEnvironment::OfflineLocal { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| {
                                let mut st = state.write();
                                st.settings.api_env = ApiEnvironment::OfflineLocal;
                                st.settings.offline_mode = true;
                                st.settings.endpoints = ApiEndpointMap::for_environment(ApiEnvironment::OfflineLocal);
                                let _ = svc_off.storage.save_settings(&st.settings);
                            },
                            "Offline Local-First"
                        }
                        button {
                            class: if snapshot.settings.api_env == ApiEnvironment::Online { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| {
                                let mut st = state.write();
                                st.settings.api_env = ApiEnvironment::Online;
                                st.settings.offline_mode = false;
                                st.settings.endpoints = ApiEndpointMap::for_environment(ApiEnvironment::Online);
                                let _ = svc_on.storage.save_settings(&st.settings);
                            },
                            "Online Endpoints"
                        }
                        button {
                            class: if snapshot.settings.api_env == ApiEnvironment::Test { "btn-primary" } else { "btn-neutral" },
                            onclick: move |_| {
                                let mut st = state.write();
                                st.settings.api_env = ApiEnvironment::Test;
                                st.settings.offline_mode = false;
                                st.settings.endpoints = ApiEndpointMap::for_environment(ApiEnvironment::Test);
                                let _ = svc_test.storage.save_settings(&st.settings);
                            },
                            "Sandbox Endpoints"
                        }
                    }
                    p { style: "font-size:12px; color:#646A73;", "OAPI Base: {snapshot.settings.endpoints.oapi}" }
                }

                div { style: "padding:16px; border:1px solid #EFF1F4; border-radius:12px; background:#FFFFFF; display:flex; flex-wrap:wrap; gap:10px;",
                    button {
                        class: "btn-outline",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.dialog_locked = true;
                            st.modal = ModalState::PermissionGuide;
                        },
                        "Permission Guide"
                    }
                    button {
                        class: "btn-outline",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.dialog_locked = true;
                            st.modal = ModalState::QuotaGate { is_logged_in: false };
                        },
                        "Account Quota Dialog"
                    }
                }
            }
        }
    }
}
