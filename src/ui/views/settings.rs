//! Application Settings view: Locale, Save Path, API environment, and OS permission modals.

use dioxus::prelude::*;

use crate::models::{ApiEndpointMap, ApiEnvironment, LocaleId};
use crate::state::{AppState, ModalState};

/// Settings & diagnostics view.
#[component]
pub fn SettingsView(mut state: Signal<AppState>) -> Element {
    let snapshot = state.read().clone();
    let strings = snapshot.strings();
    let locale_code = snapshot.settings.locale.code();

    rsx! {
        div { class: "workspace-wrap",
            h2 { style: "font-size:20px; color:#212121;", "{strings.nav_settings}" }

            div { style: "display:flex; flex-direction:column; gap:14px; max-width:620px;",
                div { style: "padding:16px; border:1px solid #F1F1F1; border-radius:4px; display:flex; flex-direction:column; gap:8px;",
                    label { style: "font-size:14px; font-weight:600; color:#212121;", "Language / Locale" }
                    select {
                        class: "sort-select",
                        value: "{locale_code}",
                        onchange: move |ev| {
                            let loc = LocaleId::from_code(&ev.value());
                            state.write().set_locale(loc);
                        },
                        option { value: "en-us", "English (en-us)" }
                        option { value: "id-id", "Bahasa Indonesia (id-id)" }
                        option { value: "zh-cn", "简体中文 (zh-cn)" }
                        option { value: "zh-tw", "繁體中文 (zh-tw)" }
                    }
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
                        "Preview Permission Guide"
                    }
                    button {
                        class: "btn-outline",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.dialog_locked = true;
                            st.modal = ModalState::QuotaGate { is_logged_in: false };
                        },
                        "Preview Login Quota Gate"
                    }
                    button {
                        class: "btn-outline",
                        onclick: move |_| {
                            let mut st = state.write();
                            st.dialog_locked = true;
                            st.modal = ModalState::QuotaGate { is_logged_in: true };
                        },
                        "Preview Upgrade Gate"
                    }
                }
            }
        }
    }
}
