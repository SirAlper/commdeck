//! The serial port form: its state, its validation and its view.

use commdeck_serial::{
    Backend, DataBits, FlowControl, Parity, PortDescription, SerialConfig, StopBits,
};

/// Baud rates offered in the picker; any other whole number can be typed.
pub const COMMON_BAUD_RATES: &[u32] = &[
    300, 1_200, 2_400, 4_800, 9_600, 19_200, 38_400, 57_600, 115_200, 230_400, 460_800, 921_600,
];

/// The text shown under an empty path.
pub const PATH_REQUIRED: &str = "Enter a port path.";
/// The text shown under a baud rate that is not a whole number.
pub const BAUD_NOT_A_NUMBER: &str = "Enter a whole number.";
/// The text shown under a baud rate of 0.
pub const BAUD_ZERO: &str = "Must be above 0.";

/// What is wrong with each field, if anything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldErrors {
    /// The port path.
    pub path: Option<&'static str>,
    /// The baud rate.
    pub baud_rate: Option<&'static str>,
}

/// The fields of the serial form, as typed.
#[derive(Debug, Clone)]
pub struct SerialForm {
    /// The device path; free text, so ptys and unlisted devices can be used.
    pub path: String,
    /// The baud rate as typed.
    pub baud_rate: String,
    /// Data bits.
    pub data_bits: DataBits,
    /// Parity.
    pub parity: Parity,
    /// Stop bits.
    pub stop_bits: StopBits,
    /// Flow control.
    pub flow_control: FlowControl,
    /// The backend the port is opened with.
    pub backend: Backend,
    /// The ports found by the last refresh.
    pub ports: Vec<PortDescription>,
    /// Why the last refresh failed, if it did.
    pub ports_error: Option<String>,
}

impl Default for SerialForm {
    fn default() -> Self {
        Self {
            path: String::new(),
            baud_rate: "115200".to_owned(),
            data_bits: DataBits::Eight,
            parity: Parity::None,
            stop_bits: StopBits::One,
            flow_control: FlowControl::None,
            backend: Backend::default(),
            ports: Vec::new(),
            ports_error: None,
        }
    }
}

impl SerialForm {
    /// The configuration the form describes.
    ///
    /// # Errors
    ///
    /// The fields that are not valid, each with the text shown under it.
    pub fn to_config(&self) -> Result<SerialConfig, FieldErrors> {
        let mut errors = FieldErrors::default();
        let path = self.path.trim();
        if path.is_empty() {
            errors.path = Some(PATH_REQUIRED);
        }
        let baud_rate = match self.baud_rate.trim().parse::<u32>() {
            Ok(0) => {
                errors.baud_rate = Some(BAUD_ZERO);
                0
            }
            Ok(rate) => rate,
            Err(_) => {
                errors.baud_rate = Some(BAUD_NOT_A_NUMBER);
                0
            }
        };
        if errors != FieldErrors::default() {
            return Err(errors);
        }
        Ok(SerialConfig {
            baud_rate,
            data_bits: self.data_bits,
            parity: self.parity,
            stop_bits: self.stop_bits,
            flow_control: self.flow_control,
            ..SerialConfig::new(path)
        })
    }

    /// Lists the ports again with the selected backend.
    pub fn refresh_ports(&mut self) {
        match commdeck_serial::list_ports_with(self.backend) {
            Ok(ports) => {
                self.ports = ports;
                self.ports_error = None;
            }
            Err(error) => {
                self.ports.clear();
                self.ports_error = Some(error.to_string());
            }
        }
    }

    /// Draws the form; the fields are read-only unless `editable`.
    pub fn ui(&mut self, ui: &mut egui::Ui, editable: bool) {
        let errors = self.to_config().err().unwrap_or_default();
        ui.add_enabled_ui(editable, |ui| {
            egui::Grid::new("serial-form")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    let label = ui.label("Port");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.path)
                                .hint_text("/dev/ttyUSB0")
                                .desired_width(200.0),
                        )
                        .labelled_by(label.id);
                        egui::ComboBox::new("serial-ports", "Ports")
                            .selected_text("Choose")
                            .show_ui(ui, |ui| {
                                if self.ports.is_empty() {
                                    ui.label("No ports found");
                                }
                                for port in &self.ports {
                                    let text = if port.description.is_empty() {
                                        port.path.clone()
                                    } else {
                                        format!("{} — {}", port.path, port.description)
                                    };
                                    ui.selectable_value(&mut self.path, port.path.clone(), text);
                                }
                            });
                        if ui.button("Refresh").clicked() {
                            self.refresh_ports();
                        }
                    });
                    ui.end_row();
                    field_error(ui, errors.path);
                    if let Some(error) = &self.ports_error {
                        ui.label("");
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            format!("Listing ports failed: {error}"),
                        );
                        ui.end_row();
                    }

                    let label = ui.label("Baud rate");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.baud_rate).desired_width(90.0))
                            .labelled_by(label.id);
                        egui::ComboBox::new("serial-baud", "Common rates")
                            .selected_text("Choose")
                            .show_ui(ui, |ui| {
                                for rate in COMMON_BAUD_RATES {
                                    ui.selectable_value(
                                        &mut self.baud_rate,
                                        rate.to_string(),
                                        rate.to_string(),
                                    );
                                }
                            });
                    });
                    ui.end_row();
                    field_error(ui, errors.baud_rate);

                    ui.label("Frame");
                    ui.horizontal_wrapped(|ui| {
                        choice(
                            ui,
                            "Data bits",
                            &mut self.data_bits,
                            &[
                                (DataBits::Five, "5"),
                                (DataBits::Six, "6"),
                                (DataBits::Seven, "7"),
                                (DataBits::Eight, "8"),
                            ],
                        );
                        choice(
                            ui,
                            "Parity",
                            &mut self.parity,
                            &[
                                (Parity::None, "None"),
                                (Parity::Odd, "Odd"),
                                (Parity::Even, "Even"),
                                (Parity::Mark, "Mark"),
                                (Parity::Space, "Space"),
                            ],
                        );
                        choice(
                            ui,
                            "Stop bits",
                            &mut self.stop_bits,
                            &[
                                (StopBits::One, "1"),
                                (StopBits::OnePointFive, "1.5"),
                                (StopBits::Two, "2"),
                            ],
                        );
                    });
                    ui.end_row();

                    ui.label("");
                    ui.horizontal_wrapped(|ui| {
                        choice(
                            ui,
                            "Flow control",
                            &mut self.flow_control,
                            &[
                                (FlowControl::None, "None"),
                                (FlowControl::Software, "XON/XOFF"),
                                (FlowControl::Hardware, "RTS/CTS"),
                            ],
                        );
                        if Backend::ALL.len() > 1 {
                            let backends: Vec<(Backend, &str)> = Backend::ALL
                                .iter()
                                .map(|b| (*b, backend_name(*b)))
                                .collect();
                            choice(ui, "Backend", &mut self.backend, &backends);
                        }
                    });
                    ui.end_row();
                });
        });
    }
}

/// The name a backend is shown with.
pub fn backend_name(backend: Backend) -> &'static str {
    match backend {
        #[cfg(feature = "fb")]
        Backend::Ferrobridge => "wjwwood/serial (ferrobridge)",
        #[cfg(feature = "serialport")]
        Backend::Serialport => "serialport (Rust)",
    }
}

fn field_error(ui: &mut egui::Ui, error: Option<&str>) {
    if let Some(error) = error {
        ui.label("");
        ui.colored_label(ui.visuals().error_fg_color, error);
        ui.end_row();
    }
}

/// A combo box named `label` (shown after it, and its accessible name).
fn choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut T,
    options: &[(T, &str)],
) {
    let selected = options
        .iter()
        .find(|(v, _)| v == value)
        .map_or("", |(_, name)| *name);
    egui::ComboBox::new(label, label)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for (option, name) in options {
                ui.selectable_value(value, *option, *name);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(path: &str, baud: &str) -> SerialForm {
        SerialForm {
            path: path.to_owned(),
            baud_rate: baud.to_owned(),
            ..SerialForm::default()
        }
    }

    #[test]
    fn a_valid_form_gives_its_config() {
        let mut f = form("  /dev/ttyUSB0 ", " 9600");
        f.parity = Parity::Even;
        f.stop_bits = StopBits::Two;
        let config = f.to_config().unwrap();
        assert_eq!(config.path, "/dev/ttyUSB0");
        assert_eq!(config.baud_rate, 9600);
        assert_eq!(config.parity, Parity::Even);
        assert_eq!(config.stop_bits, StopBits::Two);
        assert_eq!(config.read_timeout, SerialConfig::new("x").read_timeout);
    }

    #[test]
    fn an_empty_path_is_reported() {
        let errors = form(" ", "115200").to_config().unwrap_err();
        assert_eq!(
            errors,
            FieldErrors {
                path: Some(PATH_REQUIRED),
                baud_rate: None
            }
        );
    }

    #[test]
    fn a_bad_baud_rate_is_reported() {
        assert_eq!(
            form("/dev/x", "fast").to_config().unwrap_err().baud_rate,
            Some(BAUD_NOT_A_NUMBER)
        );
        assert_eq!(
            form("/dev/x", "-1").to_config().unwrap_err().baud_rate,
            Some(BAUD_NOT_A_NUMBER)
        );
        assert_eq!(
            form("/dev/x", "0").to_config().unwrap_err().baud_rate,
            Some(BAUD_ZERO)
        );
    }

    #[test]
    fn every_error_is_reported_at_once() {
        let errors = form("", "").to_config().unwrap_err();
        assert_eq!(errors.path, Some(PATH_REQUIRED));
        assert_eq!(errors.baud_rate, Some(BAUD_NOT_A_NUMBER));
    }

    #[test]
    fn the_defaults_are_115200_8n1() {
        let f = SerialForm::default();
        assert_eq!(f.baud_rate, "115200");
        assert_eq!(
            (f.data_bits, f.parity, f.stop_bits),
            (DataBits::Eight, Parity::None, StopBits::One)
        );
    }
}
