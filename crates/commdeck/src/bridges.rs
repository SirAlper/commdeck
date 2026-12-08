//! The Bridges module: serial ↔ TCP and serial ↔ MQTT bridges, saved in profiles (ADR-0004,
//! ADR-0007).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use commdeck_core::bridge::{BridgeHandle, BridgeStats, spawn_bridge};
use commdeck_core::net::{TcpServerDriver, TcpServerSpec};
use commdeck_core::profile::{
    BridgeLink, BridgeProfile, DEFAULT_MQTT_PORT, FlowControlSetting, MqttSettings, ParitySetting,
    Profile, SerialSettings, StopBitsSetting, TcpSettings,
};
use commdeck_core::{Qos, Waker};
use commdeck_mqtt::{ConnectOptions, MqttDriver, MqttSpec, PublishTo};
use commdeck_serial::{Backend, DataBits, FlowControl, Parity, SerialDriver, SerialSpec, StopBits};

use crate::serial_form::SerialForm;

/// The text shown under a bind address that is not `ip:port`.
pub const BAD_BIND: &str = "Enter an address like 127.0.0.1:7000.";
/// The text shown under a broker port that is not 1–65535.
pub const BAD_MQTT_PORT: &str = "Enter a broker port from 1 to 65535.";

/// What a bridge connects the serial port to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeKind {
    /// A TCP server, like ser2net.
    Tcp,
    /// Topics on an MQTT broker.
    Mqtt,
}

impl BridgeKind {
    /// The name shown in the picker.
    pub fn name(self) -> &'static str {
        match self {
            BridgeKind::Tcp => "TCP server",
            BridgeKind::Mqtt => "MQTT broker",
        }
    }
}

/// The MQTT side of a bridge, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqttFields {
    /// The broker's host.
    pub host: String,
    /// The broker's port.
    pub port: String,
    /// The client id; made up if empty.
    pub client_id: String,
    /// The topic filter whose messages go to the device.
    pub subscribe: String,
    /// The topic the device's data goes to.
    pub publish: String,
    /// The QoS for both directions.
    pub qos: Qos,
    /// One message per line from the device.
    pub split_lines: bool,
}

impl Default for MqttFields {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_owned(),
            port: DEFAULT_MQTT_PORT.to_string(),
            client_id: String::new(),
            subscribe: "commdeck/device/in".to_owned(),
            publish: "commdeck/device/out".to_owned(),
            qos: Qos::AtMostOnce,
            split_lines: true,
        }
    }
}

impl MqttFields {
    fn from_settings(m: &MqttSettings) -> Self {
        Self {
            host: m.host.clone(),
            port: m.port.to_string(),
            client_id: m.client_id.clone(),
            subscribe: m.subscribe.clone(),
            publish: m.publish.clone(),
            qos: Qos::from_level(m.qos).unwrap_or_default(),
            split_lines: m.split_lines,
        }
    }

    /// The settings the fields describe.
    ///
    /// # Errors
    ///
    /// The text of the first field that is not valid.
    pub fn to_settings(&self) -> Result<MqttSettings, String> {
        let port = match self.port.trim().parse::<u16>() {
            Ok(port) if port != 0 => port,
            _ => return Err(BAD_MQTT_PORT.to_owned()),
        };
        let settings = MqttSettings {
            host: self.host.trim().to_owned(),
            port,
            client_id: self.client_id.trim().to_owned(),
            subscribe: self.subscribe.trim().to_owned(),
            publish: self.publish.trim().to_owned(),
            qos: self.qos.level(),
            split_lines: self.split_lines,
        };
        match settings.problem() {
            Some(problem) => Err(capitalised(problem)),
            None => Ok(settings),
        }
    }
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

/// The warning shown for a bind address other than loopback.
pub fn exposure_warning(bind: SocketAddr) -> String {
    format!(
        "Reachable from the network: anyone who can reach {bind} can use this device. \
         There is no password or encryption."
    )
}

/// One bridge: its settings, and its running bridge if started.
pub struct BridgeEntry {
    /// A name for people.
    pub name: String,
    /// The serial side.
    pub form: SerialForm,
    /// What the serial port is bridged to.
    pub kind: BridgeKind,
    /// The TCP listening address, as typed (a TCP bridge).
    pub bind: String,
    /// The broker and topics (an MQTT bridge).
    pub mqtt: MqttFields,
    handle: Option<BridgeHandle>,
    last: Option<BridgeStats>,
}

impl std::fmt::Debug for BridgeEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BridgeEntry")
            .field("name", &self.name)
            .field("path", &self.form.path)
            .field("kind", &self.kind)
            .field("bind", &self.bind)
            .field("stats", &self.stats())
            .finish_non_exhaustive()
    }
}

impl BridgeEntry {
    /// A new bridge called `name`, listening on loopback.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            form: SerialForm::default(),
            kind: BridgeKind::Tcp,
            bind: TcpSettings::default().bind.to_string(),
            mqtt: MqttFields::default(),
            handle: None,
            last: None,
        }
    }

    /// The bridge from a profile entry.
    pub fn from_profile(profile: &BridgeProfile) -> Self {
        let s = &profile.serial;
        let form = SerialForm {
            path: s.path.clone(),
            baud_rate: s.baud_rate.to_string(),
            data_bits: match s.data_bits {
                5 => DataBits::Five,
                6 => DataBits::Six,
                7 => DataBits::Seven,
                _ => DataBits::Eight,
            },
            parity: match s.parity {
                ParitySetting::None => Parity::None,
                ParitySetting::Odd => Parity::Odd,
                ParitySetting::Even => Parity::Even,
                ParitySetting::Mark => Parity::Mark,
                ParitySetting::Space => Parity::Space,
            },
            stop_bits: match s.stop_bits {
                StopBitsSetting::One => StopBits::One,
                StopBitsSetting::OnePointFive => StopBits::OnePointFive,
                StopBitsSetting::Two => StopBits::Two,
            },
            flow_control: match s.flow_control {
                FlowControlSetting::None => FlowControl::None,
                FlowControlSetting::Software => FlowControl::Software,
                FlowControlSetting::Hardware => FlowControl::Hardware,
            },
            backend: s
                .backend
                .as_deref()
                .and_then(backend_from_key)
                .unwrap_or_default(),
            ..SerialForm::default()
        };
        let mut entry = Self {
            form,
            ..Self::new(profile.name.clone())
        };
        match profile.link() {
            BridgeLink::Tcp(tcp) => entry.bind = tcp.bind.to_string(),
            BridgeLink::Mqtt(mqtt) => {
                entry.kind = BridgeKind::Mqtt;
                entry.mqtt = MqttFields::from_settings(&mqtt);
            }
        }
        entry
    }

    /// The profile entry for this bridge.
    ///
    /// # Errors
    ///
    /// The text of the first field that is not valid.
    pub fn to_profile(&self) -> Result<BridgeProfile, String> {
        let config = self.form.to_config().map_err(|errors| {
            errors
                .path
                .or(errors.baud_rate)
                .unwrap_or("invalid serial settings")
                .to_owned()
        })?;
        let serial = SerialSettings {
            path: config.path,
            baud_rate: config.baud_rate,
            data_bits: match config.data_bits {
                DataBits::Five => 5,
                DataBits::Six => 6,
                DataBits::Seven => 7,
                DataBits::Eight => 8,
            },
            parity: match config.parity {
                Parity::None => ParitySetting::None,
                Parity::Odd => ParitySetting::Odd,
                Parity::Even => ParitySetting::Even,
                Parity::Mark => ParitySetting::Mark,
                Parity::Space => ParitySetting::Space,
            },
            stop_bits: match config.stop_bits {
                StopBits::One => StopBitsSetting::One,
                StopBits::OnePointFive => StopBitsSetting::OnePointFive,
                StopBits::Two => StopBitsSetting::Two,
            },
            flow_control: match config.flow_control {
                FlowControl::None => FlowControlSetting::None,
                FlowControl::Software => FlowControlSetting::Software,
                FlowControl::Hardware => FlowControlSetting::Hardware,
            },
            backend: (self.form.backend != Backend::default())
                .then(|| backend_key(self.form.backend).to_owned()),
        };
        Ok(match self.kind {
            BridgeKind::Tcp => {
                let bind = self.bind_addr().map_err(str::to_owned)?;
                BridgeProfile::tcp(self.name.clone(), serial, TcpSettings { bind })
            }
            BridgeKind::Mqtt => {
                BridgeProfile::mqtt(self.name.clone(), serial, self.mqtt.to_settings()?)
            }
        })
    }

    /// What is wrong with the network side, if anything.
    pub fn link_error(&self) -> Option<String> {
        match self.kind {
            BridgeKind::Tcp => self.bind_addr().err().map(str::to_owned),
            BridgeKind::Mqtt => self.mqtt.to_settings().err(),
        }
    }

    /// The bind address.
    ///
    /// # Errors
    ///
    /// [`BAD_BIND`] if it is not `ip:port`.
    pub fn bind_addr(&self) -> Result<SocketAddr, &'static str> {
        self.bind.trim().parse().map_err(|_| BAD_BIND)
    }

    /// Whether the bridge thread runs.
    pub fn is_running(&self) -> bool {
        self.handle.as_ref().is_some_and(|h| h.stats().running)
    }

    /// The current counters, or the last ones after the bridge stopped.
    pub fn stats(&self) -> Option<BridgeStats> {
        self.handle
            .as_ref()
            .map(BridgeHandle::stats)
            .or_else(|| self.last.clone())
    }

    /// Starts the bridge. Returns `false` if it runs already or a field is not valid.
    pub fn start(&mut self, waker: Waker) -> bool {
        if self.handle.is_some() {
            return false;
        }
        let Ok(config) = self.form.to_config() else {
            return false;
        };
        tracing::info!(name = %self.name, path = %config.path, kind = ?self.kind, "starting bridge");
        let serial = SerialSpec {
            config,
            backend: self.form.backend,
        };
        let handle = match self.kind {
            BridgeKind::Tcp => {
                let Ok(bind) = self.bind_addr() else {
                    return false;
                };
                spawn_bridge::<SerialDriver, TcpServerDriver>(
                    serial,
                    TcpServerSpec { bind },
                    ["serial", "TCP"],
                    waker,
                )
            }
            BridgeKind::Mqtt => {
                let Ok(settings) = self.mqtt.to_settings() else {
                    return false;
                };
                spawn_bridge::<SerialDriver, MqttDriver>(
                    serial,
                    mqtt_spec(&settings),
                    ["serial", "MQTT"],
                    waker,
                )
            }
        };
        self.handle = Some(handle);
        self.last = None;
        true
    }

    /// Stops the bridge and waits for its threads; the counters stay visible.
    pub fn stop(&mut self) {
        if let Some(handle) = self.handle.take() {
            self.last = Some(handle.stats());
            handle.stop();
            if let Some(last) = &mut self.last {
                last.running = false;
            }
            tracing::info!(name = %self.name, "bridge stopped");
        }
    }

    /// Joins a bridge that stopped by itself (a side closed).
    fn reap(&mut self) {
        if self.handle.as_ref().is_some_and(|h| !h.stats().running) {
            self.stop();
        }
    }
}

/// The endpoint spec of a bridge's MQTT side: the subscribed topic feeds the device, and the
/// device's data is published (by line, if asked).
pub fn mqtt_spec(settings: &MqttSettings) -> MqttSpec {
    let qos = Qos::from_level(settings.qos).unwrap_or_default();
    let mut connect = ConnectOptions::new(settings.host.clone(), settings.port);
    connect.client_id = settings.client_id.clone();
    let mut spec = MqttSpec::new(connect);
    if !settings.subscribe.is_empty() {
        spec.subscriptions.push((settings.subscribe.clone(), qos));
    }
    if !settings.publish.is_empty() {
        spec.publish_to = Some(PublishTo {
            topic: settings.publish.clone(),
            qos,
            retain: false,
        });
    }
    spec.split_lines = settings.split_lines;
    spec
}

/// The key a backend is saved under in profiles.
pub fn backend_key(backend: Backend) -> &'static str {
    match backend {
        #[cfg(feature = "fb")]
        Backend::Ferrobridge => "ferrobridge",
        #[cfg(feature = "serialport")]
        Backend::Serialport => "serialport",
    }
}

fn backend_from_key(key: &str) -> Option<Backend> {
    Backend::ALL
        .iter()
        .copied()
        .find(|b| backend_key(*b) == key)
}

/// The Bridges module.
#[derive(Debug, Default)]
pub struct BridgesView {
    /// The bridges of the current profile.
    pub entries: Vec<BridgeEntry>,
    /// Where the current profile was opened from or saved to.
    pub profile_path: Option<PathBuf>,
    notice: Option<String>,
}

impl BridgesView {
    /// The note shown after opening or saving a profile.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// The current bridges as a profile.
    ///
    /// # Errors
    ///
    /// The first bridge with an invalid field, and what is wrong.
    pub fn to_profile(&self) -> Result<Profile, String> {
        let bridges = self
            .entries
            .iter()
            .map(|e| {
                e.to_profile()
                    .map_err(|error| format!("bridge \"{}\": {error}", e.name))
            })
            .collect::<Result<_, _>>()?;
        Ok(Profile::new(bridges))
    }

    /// Replaces the bridges with the profile's; running bridges are stopped.
    pub fn load(&mut self, profile: &Profile) {
        for entry in &mut self.entries {
            entry.stop();
        }
        self.entries = profile
            .bridges
            .iter()
            .map(BridgeEntry::from_profile)
            .collect();
    }

    /// Saves the bridges to `path`.
    ///
    /// # Errors
    ///
    /// The text to show.
    pub fn save_to(&mut self, path: &Path) -> Result<(), String> {
        self.to_profile()?.save(path).map_err(|e| e.to_string())?;
        self.profile_path = Some(path.to_owned());
        Ok(())
    }

    /// Opens the profile at `path`.
    ///
    /// # Errors
    ///
    /// The text to show.
    pub fn open_from(&mut self, path: &Path) -> Result<(), String> {
        let profile = Profile::load(path).map_err(|e| e.to_string())?;
        self.load(&profile);
        self.profile_path = Some(path.to_owned());
        Ok(())
    }

    /// Draws the module.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        for entry in &mut self.entries {
            entry.reap();
        }
        let waker = {
            let ctx = ui.ctx().clone();
            move || -> Waker {
                let ctx = ctx.clone();
                Arc::new(move || ctx.request_repaint())
            }
        };

        ui.horizontal_wrapped(|ui| {
            if ui.button("New bridge").clicked() {
                let name = format!("Bridge {}", self.entries.len() + 1);
                self.entries.push(BridgeEntry::new(name));
            }
            if ui.button("Open profile…").clicked() {
                self.open_dialog();
            }
            if ui.button("Save profile…").clicked() {
                self.save_dialog();
            }
            if let Some(path) = &self.profile_path {
                ui.label(egui::RichText::new(path.display().to_string()).weak());
            }
        });
        if let Some(notice) = &self.notice {
            ui.colored_label(ui.visuals().warn_fg_color, notice);
        }
        ui.separator();
        if self.entries.is_empty() {
            ui.label(
                "No bridges yet. A bridge exposes a serial port as a TCP server, like ser2net, \
                 or joins it to topics on an MQTT broker.",
            );
        }

        let mut remove = None;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for (i, entry) in self.entries.iter_mut().enumerate() {
                    ui.push_id(i, |ui| {
                        if entry_ui(ui, entry, &waker) {
                            remove = Some(i);
                        }
                    });
                    ui.separator();
                }
            });
        if let Some(i) = remove {
            let mut entry = self.entries.remove(i);
            entry.stop();
        }
    }

    fn open_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("CommDeck profile", &["toml"])
            .pick_file()
        else {
            return;
        };
        self.notice = match self.open_from(&path) {
            Ok(()) => Some(format!("Opened {}.", path.display())),
            Err(error) => Some(format!("Opening {} failed: {error}", path.display())),
        };
    }

    fn save_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("commdeck-profile.toml")
            .add_filter("CommDeck profile", &["toml"])
            .save_file()
        else {
            return;
        };
        self.notice = match self.save_to(&path) {
            Ok(()) => Some(format!("Saved {}.", path.display())),
            Err(error) => Some(format!("Saving failed: {error}")),
        };
    }
}

/// Draws one bridge; returns whether "Remove" was clicked.
fn entry_ui(ui: &mut egui::Ui, entry: &mut BridgeEntry, waker: &dyn Fn() -> Waker) -> bool {
    let running = entry.handle.is_some();
    let mut remove = false;
    ui.horizontal(|ui| {
        let label = ui.label("Name");
        ui.add_enabled(
            !running,
            egui::TextEdit::singleline(&mut entry.name).desired_width(200.0),
        )
        .labelled_by(label.id);
        if running {
            if ui.button("Stop").clicked() {
                entry.stop();
            }
        } else {
            let valid = entry.form.to_config().is_ok() && entry.link_error().is_none();
            if ui.add_enabled(valid, egui::Button::new("Start")).clicked() {
                entry.start(waker());
            }
            if ui.button("Remove").clicked() {
                remove = true;
            }
        }
    });
    entry.form.ui(ui, !running);
    ui.add_enabled_ui(!running, |ui| {
        ui.horizontal(|ui| {
            ui.label("Bridge to");
            for kind in [BridgeKind::Tcp, BridgeKind::Mqtt] {
                ui.selectable_value(&mut entry.kind, kind, kind.name());
            }
        });
        match entry.kind {
            BridgeKind::Tcp => tcp_ui(ui, entry),
            BridgeKind::Mqtt => mqtt_ui(ui, &mut entry.mqtt),
        }
    });
    if let Some(stats) = entry.stats() {
        ui.label(stats_text(entry.kind, &stats));
        for error in &stats.errors {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }
    remove
}

fn tcp_ui(ui: &mut egui::Ui, entry: &mut BridgeEntry) {
    ui.horizontal(|ui| {
        let label = ui.label("TCP listen on");
        ui.add(egui::TextEdit::singleline(&mut entry.bind).desired_width(200.0))
            .labelled_by(label.id);
    });
    match entry.bind_addr() {
        Err(error) => {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        Ok(bind) if !bind.ip().is_loopback() => {
            ui.colored_label(ui.visuals().warn_fg_color, exposure_warning(bind));
        }
        Ok(_) => {}
    }
}

fn mqtt_ui(ui: &mut egui::Ui, mqtt: &mut MqttFields) {
    let field = |ui: &mut egui::Ui, label: &str, text: &mut String, width: f32| {
        let label = ui.label(label);
        ui.add(egui::TextEdit::singleline(text).desired_width(width))
            .labelled_by(label.id);
    };
    ui.horizontal(|ui| {
        field(ui, "Broker", &mut mqtt.host, 160.0);
        field(ui, "Port", &mut mqtt.port, 60.0);
        field(ui, "Client id", &mut mqtt.client_id, 140.0);
    });
    ui.horizontal(|ui| {
        field(ui, "To device from", &mut mqtt.subscribe, 180.0);
        field(ui, "From device to", &mut mqtt.publish, 180.0);
    });
    ui.horizontal(|ui| {
        egui::ComboBox::new("bridge-mqtt-qos", "QoS")
            .selected_text(format!("QoS {}", mqtt.qos.level()))
            .show_ui(ui, |ui| {
                for qos in Qos::ALL {
                    ui.selectable_value(&mut mqtt.qos, qos, format!("QoS {}", qos.level()));
                }
            });
        ui.checkbox(&mut mqtt.split_lines, "One message per line");
    });
    if let Err(error) = mqtt.to_settings() {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
}

/// The status line of a bridge of `kind`.
pub fn stats_text(kind: BridgeKind, stats: &BridgeStats) -> String {
    match kind {
        BridgeKind::Tcp => {
            let state = if stats.running {
                match stats.b_bound {
                    Some(bound) => format!("Running on {bound}"),
                    None => "Starting".to_owned(),
                }
            } else {
                "Stopped".to_owned()
            };
            format!(
                "{state} · {} client(s) · device → network {} B · network → device {} B · discarded {} B",
                stats.b_peers.len(),
                stats.a_to_b,
                stats.b_to_a,
                stats.discarded
            )
        }
        BridgeKind::Mqtt => {
            let state = match (stats.running, stats.b_open) {
                (false, _) => "Stopped",
                (true, true) => "Connected to the broker",
                (true, false) => "Connecting",
            };
            format!(
                "{state} · device → broker {} B · broker → device {} B · discarded {} B",
                stats.a_to_b, stats.b_to_a, stats.discarded
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::*;

    fn entry(path: &str, bind: &str) -> BridgeEntry {
        let mut e = BridgeEntry::new("Board");
        e.form.path = path.to_owned();
        e.bind = bind.to_owned();
        e
    }

    #[test]
    fn a_new_bridge_listens_on_loopback() {
        let e = BridgeEntry::new("x");
        assert!(e.bind_addr().is_ok_and(|a| a.ip().is_loopback()));
    }

    #[test]
    fn entries_round_trip_through_a_profile() {
        let mut view = BridgesView::default();
        let mut one = entry("/dev/ttyUSB0", "0.0.0.0:7001");
        one.form.baud_rate = "9600".to_owned();
        one.form.parity = Parity::Even;
        one.form.stop_bits = StopBits::Two;
        one.form.data_bits = DataBits::Seven;
        one.form.flow_control = FlowControl::Hardware;
        view.entries.push(one);
        view.entries.push(entry("/dev/ttyACM0", "127.0.0.1:7002"));

        let profile = view.to_profile().unwrap();
        let text = profile.to_toml().unwrap();
        let mut reopened = BridgesView::default();
        reopened.load(&Profile::from_toml(&text).unwrap());
        assert_eq!(reopened.to_profile().unwrap(), profile);
        let first = &reopened.entries[0];
        assert_eq!(
            (
                first.form.baud_rate.as_str(),
                first.form.parity,
                first.form.data_bits,
                first.bind.as_str()
            ),
            ("9600", Parity::Even, DataBits::Seven, "0.0.0.0:7001")
        );
    }

    #[test]
    fn mqtt_bridges_round_trip_and_set_version_2() {
        let mut view = BridgesView::default();
        let mut station = entry("/dev/ttyUSB0", "127.0.0.1:7000");
        station.kind = BridgeKind::Mqtt;
        station.mqtt.host = "broker.lan".to_owned();
        station.mqtt.qos = Qos::AtLeastOnce;
        station.mqtt.split_lines = false;
        view.entries.push(station);
        view.entries.push(entry("/dev/ttyACM0", "127.0.0.1:7002"));

        let profile = view.to_profile().unwrap();
        assert_eq!(profile.version, 2);
        let mut reopened = BridgesView::default();
        reopened.load(&Profile::from_toml(&profile.to_toml().unwrap()).unwrap());
        assert_eq!(reopened.to_profile().unwrap(), profile);
        let first = &reopened.entries[0];
        assert_eq!(first.kind, BridgeKind::Mqtt);
        assert_eq!(first.mqtt, view.entries[0].mqtt);
        assert_eq!(reopened.entries[1].kind, BridgeKind::Tcp);
    }

    #[test]
    fn mqtt_fields_are_checked() {
        let mut e = entry("/dev/x", "127.0.0.1:7000");
        e.kind = BridgeKind::Mqtt;
        assert_eq!(e.link_error(), None);
        e.mqtt.port = "0".to_owned();
        assert_eq!(e.link_error().as_deref(), Some(BAD_MQTT_PORT));
        e.mqtt.port = "1883".to_owned();
        e.mqtt.publish = "out/#".to_owned();
        assert!(
            e.link_error()
                .is_some_and(|m| m.starts_with("The publish topic"))
        );
        e.mqtt.publish.clear();
        e.mqtt.subscribe.clear();
        assert!(
            e.link_error()
                .is_some_and(|m| m.starts_with("Give a topic"))
        );
    }

    #[test]
    fn the_mqtt_spec_follows_the_settings() {
        let mut settings = MqttSettings::new("h");
        settings.publish = "out".to_owned();
        settings.qos = 2;
        let spec = mqtt_spec(&settings);
        assert!(spec.subscriptions.is_empty());
        assert_eq!(
            spec.publish_to,
            Some(PublishTo {
                topic: "out".to_owned(),
                qos: Qos::ExactlyOnce,
                retain: false
            })
        );
        assert!(spec.split_lines);
        settings.subscribe = "in/#".to_owned();
        assert_eq!(
            mqtt_spec(&settings).subscriptions,
            vec![("in/#".to_owned(), Qos::ExactlyOnce)]
        );
    }

    #[test]
    fn saving_and_opening_a_file_brings_the_bridges_back() {
        let path =
            std::env::temp_dir().join(format!("commdeck-bridges-{}.toml", std::process::id()));
        let mut view = BridgesView::default();
        view.entries.push(entry("/dev/ttyUSB3", "127.0.0.1:7100"));
        view.save_to(&path).unwrap();
        let mut other = BridgesView::default();
        other.open_from(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(other.to_profile(), view.to_profile());
        assert_eq!(other.profile_path.as_deref(), Some(path.as_path()));
    }

    #[test]
    fn an_invalid_entry_cannot_be_saved() {
        let mut view = BridgesView::default();
        view.entries.push(entry("", "127.0.0.1:7000"));
        assert!(view.to_profile().unwrap_err().contains("Enter a port path"));
        view.entries[0].form.path = "/dev/x".to_owned();
        view.entries[0].bind = "everywhere".to_owned();
        assert!(view.to_profile().unwrap_err().contains(BAD_BIND));
    }

    #[test]
    fn stats_read_well() {
        let stats = BridgeStats {
            running: true,
            b_bound: Some("127.0.0.1:7000".parse().unwrap()),
            a_to_b: 12,
            b_to_a: 3,
            ..BridgeStats::default()
        };
        assert_eq!(
            stats_text(BridgeKind::Tcp, &stats),
            "Running on 127.0.0.1:7000 · 0 client(s) · device → network 12 B · network → device 3 B · discarded 0 B"
        );
        assert!(stats_text(BridgeKind::Tcp, &BridgeStats::default()).starts_with("Stopped"));
        let mqtt = BridgeStats {
            running: true,
            b_open: true,
            a_to_b: 5,
            ..BridgeStats::default()
        };
        assert_eq!(
            stats_text(BridgeKind::Mqtt, &mqtt),
            "Connected to the broker · device → broker 5 B · broker → device 0 B · discarded 0 B"
        );
    }

    #[test]
    fn a_public_bind_shows_the_warning() {
        let mut view = BridgesView::default();
        view.entries.push(entry("/dev/ttyUSB0", "0.0.0.0:7000"));
        let harness = Harness::new_ui(|ui| view.ui(ui));
        harness.get_by_label(&exposure_warning("0.0.0.0:7000".parse().unwrap()));
        assert!(!harness.get_by_label("Start").accesskit_node().is_disabled());
    }

    #[test]
    fn an_invalid_entry_cannot_start() {
        let mut view = BridgesView::default();
        view.entries.push(entry("", "127.0.0.1:7000"));
        let harness = Harness::new_ui(|ui| view.ui(ui));
        assert!(harness.get_by_label("Start").accesskit_node().is_disabled());
        assert!(
            harness
                .query_by_label_contains("Reachable from the network")
                .is_none()
        );
    }
}
