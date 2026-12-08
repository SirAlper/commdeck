//! CommDeck: a desktop communications manager.

use commdeck::CommDeckApp;
use tracing_subscriber::EnvFilter;

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("CommDeck")
            // Matches the .desktop file on Linux (packaging/commdeck.desktop, StartupWMClass).
            .with_app_id("commdeck")
            .with_inner_size([960.0, 640.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "CommDeck",
        options,
        Box::new(|_cc| Ok(Box::new(CommDeckApp::new()))),
    );
    tracing::info!(
        live_endpoints = commdeck_core::live_endpoint_threads(),
        "CommDeck closed"
    );
    result
}
