//! Centralized reactive application state, route transitions, and modal/toast management.

pub mod app_state;

pub use app_state::{
    ActiveOcrSession, AppRoute, AppState, ModalState, ToastBanner, ViewportMode, WorkspaceViewMode,
};
