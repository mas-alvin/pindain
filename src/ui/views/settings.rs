//! Application Settings view persisting locale, savePath, and API profile via `SqliteStorage`.

use std::sync::Arc;

use dioxus::prelude::*;

use crate::models::{ApiEndpointMap, ApiEnvironment, LocaleId};
use crate::services::{AppServices, StorageRepository};
use crate::state::{AppState, ModalState};
use crate::ui::icons::IconBrandLogoLarge;

/// Settings & diagnostics view.
#[component]
pub fn SettingsView(mut state: Signal<AppState>) -> Element {
    let services = use_context::<Arc<AppServices>>();
    let snapshot = state.read().clone();
    let strings = snapshot.strings();
    let locale_code = snapshot.settings.locale.code();

    let svc_loc = services.clone();
    let svc_off = services.clone();
    let svc_on = services.clone();
    let svc_test = services.clone();
    let svc_dir = services.clone();

    rsx! {
        div { class: "workspace-wrap",
            h2 { style: "font-size:20px; color:#212121;", "{strings.nav_settings}" }

            div { style: "display:flex; flex-direction:column; gap:14px; max-width:640px;",
                div { style: "padding:16px; border:1px solid #F1F1F1; border-radius:4px; background:#F5F6F7; display:flex; align-items:center; gap:14px;",
                    IconBrandLogoLarge {}
                    div { style: "display:flex; flex-direction:column; gap:3px;",
                        div { style: "font-size:16px; font-weight:700; color:#212121;", "Pindain" }
                        div { style: "font-size:13px; color:#5A5A5A;", "Smart Document Scanner — Multi-Platform Rust & Dioxus" }
                    }
                }
                div { style: "padding:16px; border:1px solid #F1F1F1; border-radius:4px; display:flex; flex-direction:column; gap:8px;",
                    label { style: "font-size:14px; font-weight:600; color:#212121;", "Language / Locale" }
                    select {
                        class: "sort-select",
                        value: "{locale_code}",
                        onchange: move |ev| {
                            let loc = LocaleId::from_code(&ev.value());
                            let mut st = state.write();
                            st.set_locale(loc);
                            let _ = svc_loc.storage.save_settings(&st.settings);
                        },
                        option { value: "en-us", "English (en-us)" }
                        option { value: "id-id", "Bahasa Indonesia (id-id)" }
                        option { value: "zh-cn", "简体中文 (zh-cn)" }
                        option { value: "zh-tw", "繁體中文 (zh-tw)" }
                    }
                }

                div { style: "padding:16px; border:1px solid #F1F1F1; border-radius:4px; display:flex; flex-direction:column; gap:8px;",
                    label { style: "font-size:14px; font-weight:600; color:#212121;", "{strings.download_to}" }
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
                    p { style: "font-size:12px; color:#5A5A5A;", "Device ID: {snapshot.settings.device_id}" }
                }

                div { style: "padding:16px; border:1px solid #F1F1F1; border-radius:4px; display:flex; flex-direction:column; gap:8px;",
                    label { style: "font-size:14px; font-weight:600; color:#212121;", "API Profile" }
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
                    p { style: "font-size:12px; color:#5A5A5A;", "OAPI Base: {snapshot.settings.endpoints.oapi}" }
                }

                div { style: "padding:16px; border:1px solid #F1F1F1; border-radius:4px; display:flex; flex-wrap:wrap; gap:10px;",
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
