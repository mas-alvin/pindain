//! Floating error banner (`toast.css`) and centered copy confirmation pill (`resultWindow.html`).

use dioxus::prelude::*;

use crate::state::AppState;
use crate::ui::icons::{IconCloseToast, IconErrTip};

/// Top floating error toast matching `.err-tip-c` in `toast.css` and `resultWindow.html`.
#[component]
pub fn ErrorToastBanner(mut state: Signal<AppState>) -> Element {
    let snapshot = state.read();
    let Some(toast) = snapshot.toast.as_ref() else {
        return rsx! {};
    };
    let title = toast.title.clone();
    let msg = toast.message.clone();

    rsx! {
        div { class: "err-tip-c",
            div { class: "err-tip-err",
                IconErrTip {}
            }
            div { class: "err-font-c",
                div { class: "err-tip-title", "{title}" }
                div { class: "err-tip-desc", "{msg}" }
            }
            button {
                class: "err-tip-close",
                title: "Close",
                onclick: move |_| state.write().toast = None,
                IconCloseToast {}
            }
        }
    }
}

/// Centered translucent dark pill (`Copied to ClipBoard`) matching `.tip` in `resultWindow.html`.
#[component]
pub fn CopyToastPill(state: Signal<AppState>) -> Element {
    let snapshot = state.read();
    if !snapshot.copy_pill_visible {
        return rsx! {};
    }
    let text = snapshot.strings().copy_success;

    rsx! {
        div { class: "copy-pill", "{text}" }
    }
}
