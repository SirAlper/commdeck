//! The application state and its top-level view.

/// The CommDeck application.
#[derive(Debug, Default)]
pub struct CommDeckApp {}

impl CommDeckApp {
    /// Draws the whole application into `ui`.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.heading("CommDeck");
            ui.label(concat!("v", env!("CARGO_PKG_VERSION")));
        });
    }
}

impl eframe::App for CommDeckApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| self.ui(ui));
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::CommDeckApp;

    #[test]
    fn shows_the_product_name_and_version() {
        let mut app = CommDeckApp::default();
        let harness = Harness::new_ui(|ui| app.ui(ui));

        harness.get_by_label("CommDeck");
        harness.get_by_label(concat!("v", env!("CARGO_PKG_VERSION")));
    }
}
