//! Application screen views corresponding to `SPECIFICATION.md` §5.3 & §6.

pub mod capture_canvas;
pub mod home_launcher;
pub mod result_studio;
pub mod settings;
pub mod tools;
pub mod workspace;

use dioxus::prelude::*;

use crate::state::{AppRoute, AppState};

/// Dispatches the active screen view based on `AppState::route`.
pub fn render_active_view(state: Signal<AppState>) -> Element {
    let route = state.read().route.clone();
    match route {
        AppRoute::Workspace => rsx! { workspace::WorkspaceView { state, folders_only: false } },
        AppRoute::Folders => rsx! { workspace::WorkspaceView { state, folders_only: true } },
        AppRoute::Tools => rsx! { tools::ToolsView { state } },
        AppRoute::HomeLauncher => rsx! { home_launcher::HomeLauncherView { state } },
        AppRoute::CaptureCanvas => rsx! { capture_canvas::CaptureCanvasView { state } },
        AppRoute::ResultStudio => rsx! { result_studio::ResultStudioView { state } },
        AppRoute::Settings => rsx! { settings::SettingsView { state } },
    }
}
