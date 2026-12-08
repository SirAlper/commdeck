//! CommDeck: a desktop communications manager.

mod app;

use app::CommDeckApp;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("CommDeck")
            .with_inner_size([960.0, 640.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native(
        "CommDeck",
        options,
        Box::new(|_cc| Ok(Box::new(CommDeckApp::default()))),
    )
}
