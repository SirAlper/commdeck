//! The application state and its top-level view: the module list and the active module.

use crate::bridges::BridgesView;
use crate::connections::ConnectionsView;
use crate::mqtt::MqttClient;
use crate::net_tool::NetTool;
use crate::terminal::{ConnectionState, SerialTerminal};

/// A module of the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Module {
    /// The serial terminal (M3).
    SerialTerminal,
    /// Connections and ports (M4).
    Connections,
    /// The TCP/UDP tool (M5).
    TcpUdp,
    /// The MQTT client (M6).
    Mqtt,
    /// Serial ↔ TCP and serial ↔ MQTT bridges (M7, M6).
    Bridges,
}

impl Module {
    /// Every module, in the order the side panel lists them.
    pub const ALL: [Module; 5] = [
        Module::SerialTerminal,
        Module::Connections,
        Module::TcpUdp,
        Module::Mqtt,
        Module::Bridges,
    ];

    /// The name shown in the side panel.
    pub fn name(self) -> &'static str {
        match self {
            Module::SerialTerminal => "Serial terminal",
            Module::Connections => "Connections",
            Module::TcpUdp => "TCP/UDP",
            Module::Mqtt => "MQTT",
            Module::Bridges => "Bridges",
        }
    }

    /// The milestone a module that is not available yet comes in.
    pub fn coming_in(self) -> Option<&'static str> {
        match self {
            Module::SerialTerminal => None,
            Module::Connections => None,
            Module::TcpUdp => None,
            Module::Mqtt => None,
            Module::Bridges => None,
        }
    }
}

/// The CommDeck application. Dropping it closes every endpoint and joins its thread.
#[derive(Debug)]
pub struct CommDeckApp {
    /// The module shown.
    pub module: Module,
    /// The serial terminal.
    pub serial: SerialTerminal,
    /// The connections panel.
    pub connections: ConnectionsView,
    /// The TCP/UDP tool.
    pub net: NetTool,
    /// The MQTT client.
    pub mqtt: MqttClient,
    /// The bridges.
    pub bridges: BridgesView,
}

impl Default for CommDeckApp {
    fn default() -> Self {
        Self {
            module: Module::SerialTerminal,
            serial: SerialTerminal::default(),
            connections: ConnectionsView::default(),
            net: NetTool::default(),
            mqtt: MqttClient::default(),
            bridges: BridgesView::default(),
        }
    }
}

impl CommDeckApp {
    /// The application as it starts: the serial ports are listed once.
    pub fn new() -> Self {
        let mut app = Self::default();
        app.serial.form.refresh_ports();
        app
    }

    /// Draws the whole application into `ui`.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("modules")
            .resizable(false)
            .exact_size(170.0)
            .show(ui, |ui| {
                ui.add_space(8.0);
                ui.vertical_centered(|ui| {
                    ui.heading("CommDeck");
                    ui.label(concat!("v", env!("CARGO_PKG_VERSION")));
                });
                ui.separator();
                for module in Module::ALL {
                    let enabled = module.coming_in().is_none();
                    let response = ui.add_enabled(
                        enabled,
                        egui::Button::selectable(self.module == module, module.name()),
                    );
                    let response = match module.coming_in() {
                        Some(milestone) => {
                            response.on_disabled_hover_text(format!("Comes in {milestone}"))
                        }
                        None => response,
                    };
                    if response.clicked() {
                        self.module = module;
                    }
                }
            });
        egui::CentralPanel::default().show(ui, |ui| match self.module {
            Module::SerialTerminal => self.serial.ui(ui),
            Module::Connections => {
                let terminal_free = self.serial.state() == ConnectionState::Closed;
                if let Some(path) = self.connections.ui(ui, terminal_free) {
                    self.serial.form.path = path;
                    self.module = Module::SerialTerminal;
                }
            }
            Module::TcpUdp => self.net.ui(ui),
            Module::Mqtt => self.mqtt.ui(ui),
            Module::Bridges => self.bridges.ui(ui),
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
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::CommDeckApp;
    use crate::serial_form::PATH_REQUIRED;

    #[test]
    fn shows_the_product_name_and_version() {
        let mut app = CommDeckApp::default();
        let harness = Harness::new_ui(|ui| app.ui(ui));

        harness.get_by_label("CommDeck");
        harness.get_by_label(concat!("v", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn every_module_is_enabled() {
        let mut app = CommDeckApp::default();
        let harness = Harness::new_ui(|ui| app.ui(ui));

        for module in super::Module::ALL {
            assert!(
                !harness
                    .get_by_label(module.name())
                    .accesskit_node()
                    .is_disabled(),
                "{}",
                module.name()
            );
        }
    }

    #[test]
    fn open_in_terminal_fills_the_form_and_switches_module() {
        use crate::connections::Snapshot;

        let mut app = CommDeckApp {
            module: super::Module::Connections,
            ..CommDeckApp::default()
        };
        app.connections.set_snapshot(Snapshot {
            sockets: Ok(Vec::new()),
            ports: Ok(vec![commdeck_serial::PortDescription {
                path: "/dev/ttyACM0".to_owned(),
                description: String::new(),
                hardware_id: String::new(),
            }]),
            taken_at: None,
        });
        let mut harness = Harness::new_ui_state(|ui, app: &mut CommDeckApp| app.ui(ui), app);
        harness
            .get_by_label("Open /dev/ttyACM0 in terminal")
            .click();
        harness.run();
        assert_eq!(harness.state().module, super::Module::SerialTerminal);
        assert_eq!(harness.state().serial.form.path, "/dev/ttyACM0");
    }

    #[test]
    fn an_empty_path_shows_the_error_and_disables_open() {
        let mut app = CommDeckApp::default();
        let harness = Harness::new_ui(|ui| app.ui(ui));

        harness.get_by_label(PATH_REQUIRED);
        assert!(harness.get_by_label("Open").accesskit_node().is_disabled());
    }

    #[test]
    fn a_path_enables_open() {
        let mut app = CommDeckApp::default();
        app.serial.form.path = "/dev/null-port".to_owned();
        let harness = Harness::new_ui(|ui| app.ui(ui));

        assert!(harness.query_by_label(PATH_REQUIRED).is_none());
        assert!(!harness.get_by_label("Open").accesskit_node().is_disabled());
    }
}
