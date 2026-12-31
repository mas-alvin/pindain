//! Application Settings / Mobile "Saya" profile & preferences view.

use std::sync::Arc;

use dioxus::prelude::*;

use crate::models::{AiPackInstallState, ApiEndpointMap, ApiEnvironment, LocaleId};
use crate::services::{AppServices, StorageRepository};
use crate::state::{AppState, ModalState, ViewportMode};
use crate::ui::actions;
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
    let svc_ai_core = services.clone();
    let svc_ai_rt = services.clone();
    let svc_ai_imp_rt = services.clone();
    let svc_ai_refresh = services.clone();
    let svc_ai_def = services.clone();
    let svc_ai_unwarp = services.clone();
    let svc_ai_shadow = services.clone();
    let svc_ai_deblur = services.clone();
    let svc_ai_t0 = services.clone();
    let svc_ai_t2 = services.clone();
    let svc_ai_t4 = services.clone();
    let svc_ai_t6 = services.clone();
    let ai_status = snapshot.ai_status.clone();
    let ai_is_busy = ai_status.runtime_downloading;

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

                div { style: "padding:16px; border:1px solid #EFF1F4; border-radius:12px; background:#FFFFFF; display:flex; flex-direction:column; gap:10px;",
                    div { style: "display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:8px;",
                        div { style: "display:flex; flex-direction:column; gap:2px;",
                            label { style: "font-size:14px; font-weight:700; color:#1F2329;", "Offline AI Engine (ONNX Runtime)" }
                            span { style: "font-size:12px; color:#646A73;",
                                "100% local CPU inference · No server uploads · SHA-256 verified weights"
                            }
                        }
                        div { style: "display:flex; flex-wrap:wrap; gap:6px; align-items:center;",
                            if ai_status.is_magic_pro_ready() {
                                span { style: "font-size:11px; font-weight:700; color:#008765; background:#E6F8F3; padding:4px 10px; border-radius:999px;",
                                    "Core AI Ready"
                                }
                            } else {
                                span { style: "font-size:11px; font-weight:700; color:#B45309; background:#FEF3C7; padding:4px 10px; border-radius:999px;",
                                    "Core AI Missing"
                                }
                            }
                            if ai_status.is_offline_ocr_ready() {
                                span { style: "font-size:11px; font-weight:700; color:#0F766E; background:#E6F8F3; padding:4px 10px; border-radius:999px;",
                                    "OCR Ready (ID/EN)"
                                }
                            }
                        }
                    }

                    if let Some(ref dl_label) = ai_status.active_download_label {
                        div { style: "padding:8px 10px; border-radius:8px; background:#E6F8F3; color:#008765; font-size:12px; font-weight:600;",
                            "{dl_label}"
                        }
                    }
                    if let Some(ref err_msg) = ai_status.last_error {
                        div { style: "padding:8px 10px; border-radius:8px; background:#FEF2F2; color:#DC2626; font-size:12px;",
                            "{err_msg}"
                        }
                    }

                    div { style: "padding:10px 12px; border:1px solid #EFF1F4; border-radius:8px; background:#F9FAFB; display:flex; flex-direction:column; gap:6px;",
                        div { style: "display:flex; flex-wrap:wrap; justify-content:space-between; align-items:center; gap:8px;",
                            span { style: "font-size:12px; font-weight:600; color:#1F2329;",
                                if ai_status.runtime_installed {
                                    "ONNX Runtime Library: Ready ({ai_status.runtime_source})"
                                } else {
                                    "ONNX Runtime Library (~11 MB): Missing"
                                }
                            }
                            div { style: "display:flex; flex-wrap:wrap; gap:6px;",
                                if !ai_status.is_magic_pro_ready() {
                                    button {
                                        class: "btn-primary",
                                        style: "height:28px; min-height:28px; padding:0 12px; font-size:12px;",
                                        disabled: ai_is_busy,
                                        onclick: move |_| actions::install_ai_core_pack(svc_ai_core.clone(), state, None),
                                        "Install Core AI (~13 MB)"
                                    }
                                }
                                if !ai_status.runtime_installed {
                                    button {
                                        class: "btn-neutral",
                                        style: "height:28px; min-height:28px; padding:0 10px; font-size:12px;",
                                        disabled: ai_is_busy,
                                        onclick: move |_| actions::install_ai_runtime_only(svc_ai_rt.clone(), state),
                                        "Install Runtime Only"
                                    }
                                }
                                if !cfg!(any(target_os = "android", target_os = "ios")) {
                                    button {
                                        class: "btn-neutral",
                                        style: "height:28px; min-height:28px; padding:0 10px; font-size:12px;",
                                        disabled: ai_is_busy,
                                        onclick: move |_| actions::import_local_ai_asset(svc_ai_imp_rt.clone(), state, None),
                                        "Import Runtime"
                                    }
                                }
                                button {
                                    class: "btn-neutral",
                                    style: "height:28px; min-height:28px; padding:0 10px; font-size:12px;",
                                    onclick: move |_| actions::refresh_ai_status(svc_ai_refresh.clone(), state),
                                    "Refresh"
                                }
                            }
                        }
                        if let Some(ref rt_path) = ai_status.runtime_path {
                            span { style: "font-size:11px; color:#646A73; word-break:break-all;", "{rt_path}" }
                        }
                    }

                    for model_status in ai_status.models.iter() {
                        {
                            let model_id = model_status.id;
                            let spec = model_id.spec();
                            let size_mb = (spec.size_bytes as f64) / (1024.0 * 1024.0);
                            let installed = matches!(model_status.state, AiPackInstallState::InstalledVerified);
                            let corrupt = matches!(model_status.state, AiPackInstallState::VerificationFailed);
                            let svc_dl = services.clone();
                            let svc_rm = services.clone();
                            let svc_imp = services.clone();
                            rsx! {
                                div {
                                    key: "{model_id.id_str()}",
                                    style: "padding:10px 12px; border:1px solid #EFF1F4; border-radius:8px; display:flex; flex-direction:column; gap:6px;",
                                    div { style: "display:flex; flex-wrap:wrap; justify-content:space-between; align-items:center; gap:8px;",
                                        div { style: "display:flex; flex-wrap:wrap; align-items:center; gap:6px;",
                                            span { style: "font-size:13px; font-weight:600; color:#1F2329;", "{spec.title}" }
                                            span { style: "font-size:11px; color:#646A73; background:#F3F4F6; padding:2px 6px; border-radius:4px;", "{size_mb:.1} MB · {spec.license}" }
                                            if installed {
                                                span { style: "font-size:11px; font-weight:600; color:#008765;", "Verified" }
                                            } else if corrupt {
                                                span { style: "font-size:11px; font-weight:600; color:#DC2626;", "Hash Mismatch" }
                                            }
                                        }
                                        div { style: "display:flex; flex-wrap:wrap; gap:6px;",
                                            if !installed {
                                                button {
                                                    class: "btn-primary",
                                                    style: "height:28px; min-height:28px; padding:0 10px; font-size:12px;",
                                                    disabled: ai_is_busy,
                                                    onclick: move |_| actions::install_ai_model_pack(svc_dl.clone(), state, model_id),
                                                    if corrupt { "Re-download" } else { "Download" }
                                                }
                                            } else {
                                                button {
                                                    class: "btn-neutral",
                                                    style: "height:28px; min-height:28px; padding:0 10px; font-size:12px;",
                                                    disabled: ai_is_busy,
                                                    onclick: move |_| actions::remove_ai_model_pack(svc_rm.clone(), state, model_id),
                                                    "Remove"
                                                }
                                            }
                                            if !cfg!(any(target_os = "android", target_os = "ios")) {
                                                button {
                                                    class: "btn-neutral",
                                                    style: "height:28px; min-height:28px; padding:0 10px; font-size:12px;",
                                                    disabled: ai_is_busy,
                                                    onclick: move |_| actions::import_local_ai_asset(svc_imp.clone(), state, Some(model_id)),
                                                    "Import .onnx"
                                                }
                                            }
                                        }
                                    }
                                    span { style: "font-size:12px; color:#646A73;", "{spec.subtitle}" }
                                }
                            }
                        }
                    }

                    div { style: "display:flex; flex-wrap:wrap; gap:8px; padding-top:4px;",
                        button {
                            class: if snapshot.settings.ai_prefer_default { "btn-primary" } else { "btn-neutral" },
                            style: "height:30px; min-height:30px; padding:0 10px; font-size:12px;",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.settings.ai_prefer_default = !st.settings.ai_prefer_default;
                                let _ = svc_ai_def.storage.save_settings(&st.settings);
                            },
                            if snapshot.settings.ai_prefer_default { "Default AI on Import: ON" } else { "Default AI on Import: OFF" }
                        }
                        button {
                            class: if snapshot.settings.ai_enable_unwarp { "btn-primary" } else { "btn-neutral" },
                            style: "height:30px; min-height:30px; padding:0 10px; font-size:12px;",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.settings.ai_enable_unwarp = !st.settings.ai_enable_unwarp;
                                let _ = svc_ai_unwarp.storage.save_settings(&st.settings);
                            },
                            if snapshot.settings.ai_enable_unwarp { "UVDoc Unwarp: ON" } else { "UVDoc Unwarp: OFF" }
                        }
                        button {
                            class: if snapshot.settings.ai_enable_shadow_ai { "btn-primary" } else { "btn-neutral" },
                            style: "height:30px; min-height:30px; padding:0 10px; font-size:12px;",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.settings.ai_enable_shadow_ai = !st.settings.ai_enable_shadow_ai;
                                let _ = svc_ai_shadow.storage.save_settings(&st.settings);
                            },
                            if snapshot.settings.ai_enable_shadow_ai { "DocShadow AI: ON" } else { "DocShadow AI: OFF" }
                        }
                        button {
                            class: if snapshot.settings.ai_enable_deblur { "btn-primary" } else { "btn-neutral" },
                            style: "height:30px; min-height:30px; padding:0 10px; font-size:12px;",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.settings.ai_enable_deblur = !st.settings.ai_enable_deblur;
                                let _ = svc_ai_deblur.storage.save_settings(&st.settings);
                            },
                            if snapshot.settings.ai_enable_deblur { "NAFNet Deblur: ON" } else { "NAFNet Deblur: OFF" }
                        }
                    }

                    div { style: "display:flex; flex-wrap:wrap; align-items:center; gap:8px;",
                        span { style: "font-size:12px; font-weight:600; color:#1F2329;", "CPU Inference Threads:" }
                        button {
                            class: if snapshot.settings.ai_threads == 0 { "btn-primary" } else { "btn-neutral" },
                            style: "height:28px; min-height:28px; padding:0 10px; font-size:12px;",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.settings.ai_threads = 0;
                                let _ = svc_ai_t0.storage.save_settings(&st.settings);
                            },
                            "Auto"
                        }
                        button {
                            class: if snapshot.settings.ai_threads == 2 { "btn-primary" } else { "btn-neutral" },
                            style: "height:28px; min-height:28px; padding:0 10px; font-size:12px;",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.settings.ai_threads = 2;
                                let _ = svc_ai_t2.storage.save_settings(&st.settings);
                            },
                            "2"
                        }
                        button {
                            class: if snapshot.settings.ai_threads == 4 { "btn-primary" } else { "btn-neutral" },
                            style: "height:28px; min-height:28px; padding:0 10px; font-size:12px;",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.settings.ai_threads = 4;
                                let _ = svc_ai_t4.storage.save_settings(&st.settings);
                            },
                            "4"
                        }
                        button {
                            class: if snapshot.settings.ai_threads == 6 { "btn-primary" } else { "btn-neutral" },
                            style: "height:28px; min-height:28px; padding:0 10px; font-size:12px;",
                            onclick: move |_| {
                                let mut st = state.write();
                                st.settings.ai_threads = 6;
                                let _ = svc_ai_t6.storage.save_settings(&st.settings);
                            },
                            "6"
                        }
                    }
                    span { style: "font-size:11px; color:#646A73;", "Models Folder: {ai_status.models_dir}" }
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
