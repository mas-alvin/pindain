//! Responsive top bar with brand identity, viewport switcher, and Quick OCR action.

use dioxus::prelude::*;

use crate::state::{AppRoute, AppState, ViewportMode};
use crate::ui::icons::IconBrandLogo;

/// Persistent top navigation header supporting Desktop 520px/1280px and Mobile preview toggles.
#[component]
pub fn Topbar(mut state: Signal<AppState>) -> Element {
    let snapshot = state.read();
    let strings = snapshot.strings();
    let vp = snapshot.viewport;

    rsx! {
        header { class: "topbar",
            div { class: "brand-title",
                IconBrandLogo {}
                span { "Pindain" }
                span { class: "brand-sub", "Smart Document Scanner" }
            }
            div { class: "topbar-actions",
                div { class: "viewport-pill-group",
                    button {
                        class: if vp == ViewportMode::Expanded1280 { "viewport-pill active" } else { "viewport-pill" },
                        onclick: move |_| state.write().viewport = ViewportMode::Expanded1280,
                        "1280px"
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
                button {
                    class: "btn-primary",
                    onclick: move |_| state.write().navigate(AppRoute::HomeLauncher),
                    "{strings.nav_quick_ocr}"
                }
            }
        }
    }
}
