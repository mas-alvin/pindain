//! Unified Desktop/Web top navigation header supporting Linux, Windows, and macOS parity.

use std::sync::Arc;

use dioxus::prelude::*;

use crate::models::LocaleId;
use crate::services::{AppServices, StorageRepository};
use crate::state::{AppState, ModalState, ViewportMode};
use crate::ui::icons::{IconBrandLogo, IconCrownGold, IconInfinityBadge, IconSearch};

/// Desktop/Web topbar with Brand, live search pill, locale switch, quota status, and viewport toggles.
#[component]
pub fn Topbar(mut state: Signal<AppState>) -> Element {
    let services = use_context::<Arc<AppServices>>();
    let snapshot = state.read().clone();
    let strings = snapshot.strings();
    let vp = snapshot.viewport;
    let is_id = snapshot.settings.locale == LocaleId::IdId;
    let show_viewport_pills = !cfg!(any(target_os = "android", target_os = "ios"));

    let svc_lang = services.clone();

    rsx! {
        header { class: "topbar",
            div { class: "brand-title",
                IconBrandLogo {}
                span { "Pindain" }
                span { class: "brand-pill", "Desktop & Web" }
            }

            div { class: "topbar-search-wrap",
                IconSearch {}
                input {
                    class: "topbar-search-input",
                    r#type: "search",
                    placeholder: "{strings.search_placeholder}...",
                    value: "{snapshot.search_query}",
                    oninput: move |ev| state.write().search_query = ev.value(),
                }
            }

            div { class: "topbar-actions",
                if show_viewport_pills {
                    div { class: "viewport-pill-group",
                        button {
                            class: if vp == ViewportMode::Expanded1280 { "viewport-pill active" } else { "viewport-pill" },
                            onclick: move |_| state.write().viewport = ViewportMode::Expanded1280,
                            "Desktop"
                        }
                        button {
                            class: if vp == ViewportMode::Compact520 { "viewport-pill active" } else { "viewport-pill" },
                            onclick: move |_| state.write().viewport = ViewportMode::Compact520,
                            "520px"
                        }
                        button {
                            class: if vp == ViewportMode::Mobile { "viewport-pill active" } else { "viewport-pill" },
                            onclick: move |_| state.write().viewport = ViewportMode::Mobile,
                            "Mobile"
                        }
                    }
                }

                button {
                    class: "locale-chip",
                    title: "Switch Bahasa Indonesia / English",
                    onclick: move |_| {
                        let mut st = state.write();
                        let next = if st.settings.locale == LocaleId::IdId {
                            LocaleId::EnUs
                        } else {
                            LocaleId::IdId
                        };
                        st.set_locale(next);
                        let _ = svc_lang.storage.save_settings(&st.settings);
                    },
                    if is_id { "ID" } else { "EN" }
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

                button {
                    class: "crown-icon-btn",
                    title: "{strings.nav_settings}",
                    onclick: move |_| {
                        let mut st = state.write();
                        st.dialog_locked = true;
                        st.modal = ModalState::QuotaGate { is_logged_in: true };
                    },
                    IconCrownGold {}
                }
            }
        }
    }
}
