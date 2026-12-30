//! Clean-room multi-platform Rust/Dioxus library root for PindainApp.

pub mod models;
pub mod services;
pub mod state;
pub mod ui;

use tracing_subscriber::EnvFilter;

/// Initializes structured tracing logs across Desktop and Mobile targets.
pub fn init_logging() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .try_init();
}

/// Launches the Dioxus application using the active platform renderer feature.
pub fn launch_app() {
    init_logging();

    #[cfg(feature = "native-desktop")]
    {
        let attrs = dioxus::native::WindowAttributes::default()
            .with_title("Pindain")
            .with_inner_size(dioxus::native::LogicalSize::new(1200.0_f64, 780.0_f64))
            .with_min_inner_size(dioxus::native::LogicalSize::new(390.0_f64, 520.0_f64));
        let cfg = dioxus::native::Config::new().with_window_attributes(attrs);
        dioxus::LaunchBuilder::custom(dioxus::native::launch_cfg)
            .with_cfg(cfg)
            .launch(ui::AppRoot);
    }

    #[cfg(all(not(feature = "native-desktop"), feature = "webview-desktop"))]
    {
        let window = dioxus::desktop::WindowBuilder::new()
            .with_title("Pindain")
            .with_inner_size(dioxus::desktop::LogicalSize::new(1200.0_f64, 780.0_f64))
            .with_min_inner_size(dioxus::desktop::LogicalSize::new(390.0_f64, 520.0_f64));
        let cfg = dioxus::desktop::Config::new().with_window(window);
        dioxus::LaunchBuilder::desktop()
            .with_cfg(cfg)
            .launch(ui::AppRoot);
    }

    #[cfg(all(
        not(feature = "native-desktop"),
        not(feature = "webview-desktop"),
        feature = "mobile"
    ))]
    {
        dioxus::LaunchBuilder::mobile().launch(ui::AppRoot);
    }
}
