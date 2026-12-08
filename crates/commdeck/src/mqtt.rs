//! The MQTT module: connect to a broker, keep a list of subscriptions, publish with a QoS and
//! retain flag, and see the messages per topic.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use commdeck_core::{Command, Control, EndpointHandle, Event, Frame, MqttMeta, Qos, Waker};
use commdeck_mqtt::{ConnectOptions, Credentials, MqttDriver, MqttSpec};

use crate::hex;
use crate::log::{Direction, Rendering, visible_text};
use crate::terminal::ConnectionState;
use crate::traffic::{SendBox, send_box_ui};

/// The text shown under an empty host.
pub const HOST_REQUIRED: &str = "Enter the broker's host name or IP address.";
/// The text shown under a port that is not 1–65535.
pub const BAD_PORT: &str = "Enter a port from 1 to 65535 (1883 for MQTT).";
/// The text shown when a password is given without a user name.
pub const USER_REQUIRED: &str = "Enter a user name, or leave the password empty.";

/// The broker fields, as typed.
#[derive(Clone, PartialEq, Eq)]
pub struct BrokerForm {
    /// Host name or IP address.
    pub host: String,
    /// The TCP port.
    pub port: String,
    /// The client id; empty: one is made up.
    pub client_id: String,
    /// The user name; empty: no credentials.
    pub user: String,
    /// The password.
    pub password: String,
}

impl std::fmt::Debug for BrokerForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrokerForm")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("client_id", &self.client_id)
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

impl Default for BrokerForm {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_owned(),
            port: ConnectOptions::DEFAULT_PORT.to_string(),
            client_id: String::new(),
            user: String::new(),
            password: String::new(),
        }
    }
}

impl BrokerForm {
    /// The connection the form describes.
    ///
    /// # Errors
    ///
    /// The text to show under the field that is not valid.
    pub fn to_options(&self) -> Result<ConnectOptions, &'static str> {
        let host = self.host.trim();
        if host.is_empty() {
            return Err(HOST_REQUIRED);
        }
        let port = match self.port.trim().parse::<u16>() {
            Ok(port) if port != 0 => port,
            _ => return Err(BAD_PORT),
        };
        let user = self.user.trim();
        if user.is_empty() && !self.password.is_empty() {
            return Err(USER_REQUIRED);
        }
        let mut options = ConnectOptions::new(host, port);
        options.client_id = self.client_id.trim().to_owned();
        options.credentials = (!user.is_empty()).then(|| Credentials {
            user: user.to_owned(),
            password: self.password.clone(),
        });
        Ok(options)
    }
}

/// One topic filter in the subscription list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subscription {
    /// The topic filter.
    pub filter: String,
    /// The highest QoS to receive with.
    pub qos: Qos,
}

/// A message received or published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MqttEntry {
    /// When it happened.
    pub wall: jiff::Timestamp,
    /// Received (`Rx`) or published (`Tx`).
    pub direction: Direction,
    /// The topic.
    pub topic: String,
    /// The QoS.
    pub qos: Qos,
    /// The retain flag.
    pub retain: bool,
    /// The payload.
    pub payload: Bytes,
}

/// Whether `topic` matches the MQTT topic filter `filter` (`+`: one level, `#`: the rest).
pub fn topic_matches(filter: &str, topic: &str) -> bool {
    let mut levels = topic.split('/');
    for part in filter.split('/') {
        match (part, levels.next()) {
            ("#", _) => return true,
            ("+", Some(_)) => {}
            (part, Some(level)) if part == level => {}
            _ => return false,
        }
    }
    levels.next().is_none()
}

/// Whether an entry on `topic` is shown for the view filter `filter`: everything when it is empty,
/// an MQTT match when it has a wildcard, otherwise a part of the topic.
pub fn shown(filter: &str, topic: &str) -> bool {
    let filter = filter.trim();
    if filter.is_empty() {
        true
    } else if filter.contains(['+', '#']) {
        topic_matches(filter, topic)
    } else {
        topic.contains(filter)
    }
}

/// The MQTT module.
pub struct MqttClient {
    /// The broker fields.
    pub form: BrokerForm,
    /// The subscriptions; made on connecting, and at once while connected.
    pub subscriptions: Vec<Subscription>,
    /// The filter being typed for a new subscription.
    pub new_filter: String,
    /// Its QoS.
    pub new_qos: Qos,
    /// The topic to publish to.
    pub topic: String,
    /// The QoS to publish with.
    pub qos: Qos,
    /// The retain flag to publish with.
    pub retain: bool,
    /// The payload box.
    pub send: SendBox,
    /// Only entries whose topic this matches are shown ([`shown`]).
    pub view_filter: String,
    /// Payloads as text or hex.
    pub rendering: Rendering,
    entries: VecDeque<MqttEntry>,
    endpoint: Option<EndpointHandle>,
    state: ConnectionState,
    error: Option<String>,
    notice: Option<String>,
    zone: jiff::tz::TimeZone,
}

/// How many messages the view keeps.
pub const CAPACITY: usize = 10_000;

impl Default for MqttClient {
    fn default() -> Self {
        let mut send = SendBox::default();
        // A payload is sent as typed; a line ending is the user's choice.
        send.line_ending = crate::traffic::LineEnding::None;
        Self {
            form: BrokerForm::default(),
            subscriptions: Vec::new(),
            new_filter: String::new(),
            new_qos: Qos::AtMostOnce,
            topic: String::new(),
            qos: Qos::AtMostOnce,
            retain: false,
            send,
            view_filter: String::new(),
            rendering: Rendering::Text,
            entries: VecDeque::new(),
            endpoint: None,
            state: ConnectionState::Closed,
            error: None,
            notice: None,
            zone: jiff::tz::TimeZone::system(),
        }
    }
}

impl std::fmt::Debug for MqttClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MqttClient")
            .field("state", &self.state)
            .field("subscriptions", &self.subscriptions)
            .field("error", &self.error)
            .field("entries", &self.entries.len())
            .finish_non_exhaustive()
    }
}

impl MqttClient {
    /// Whether the session is up.
    pub fn state(&self) -> ConnectionState {
        self.state
    }

    /// The last error, with the library's text.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The last notice (a message not sent, a subscription refused).
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// The messages, oldest first.
    pub fn entries(&self) -> &VecDeque<MqttEntry> {
        &self.entries
    }

    /// Connects with the form and subscribes to the list. Returns `false` if the form is not
    /// valid or a session runs.
    pub fn connect(&mut self, waker: Waker) -> bool {
        if self.state != ConnectionState::Closed {
            return false;
        }
        let Ok(options) = self.form.to_options() else {
            return false;
        };
        let mut spec = MqttSpec::new(options);
        spec.subscriptions = self
            .subscriptions
            .iter()
            .map(|s| (s.filter.clone(), s.qos))
            .collect();
        self.endpoint = Some(commdeck_core::spawn::<MqttDriver>(spec, waker));
        self.state = ConnectionState::Opening;
        self.error = None;
        self.notice = None;
        true
    }

    /// Disconnects and waits for the session's thread.
    pub fn disconnect(&mut self) {
        if let Some(endpoint) = self.endpoint.take() {
            endpoint.close_and_join();
        }
        self.state = ConnectionState::Closed;
    }

    /// Adds the typed filter to the list (and subscribes if connected). Returns whether it was
    /// added.
    pub fn add_subscription(&mut self) -> bool {
        let filter = self.new_filter.trim().to_owned();
        if filter.is_empty() || self.subscriptions.iter().any(|s| s.filter == filter) {
            return false;
        }
        if let Some(endpoint) = &self.endpoint {
            let control = Control::Subscribe {
                filter: filter.clone(),
                qos: self.new_qos,
            };
            if let Err(error) = endpoint.send(Command::Control(control)) {
                self.notice = Some(format!("Not subscribed: {error}."));
                return false;
            }
        }
        self.subscriptions.push(Subscription {
            filter,
            qos: self.new_qos,
        });
        self.new_filter.clear();
        true
    }

    /// Removes subscription `index` (and unsubscribes if connected).
    pub fn remove_subscription(&mut self, index: usize) {
        if index >= self.subscriptions.len() {
            return;
        }
        let removed = self.subscriptions.remove(index);
        if let Some(endpoint) = &self.endpoint
            && let Err(error) =
                endpoint.send(Command::Control(Control::Unsubscribe(removed.filter)))
        {
            self.notice = Some(format!("Not unsubscribed: {error}."));
        }
    }

    /// Publishes the payload box to the topic. Returns whether it was handed to the session.
    pub fn publish_current(&mut self) -> bool {
        let Some(endpoint) = &self.endpoint else {
            return false;
        };
        let topic = self.topic.trim();
        if topic.is_empty() || topic.contains(['+', '#']) {
            self.notice = Some("Not sent: enter a topic without `+` or `#`.".to_owned());
            return false;
        }
        let payload = match self.send.payload() {
            Ok(payload) => payload,
            Err(error) => {
                self.notice = Some(format!("Not sent: {error}."));
                return false;
            }
        };
        let meta = MqttMeta {
            topic: topic.to_owned(),
            qos: self.qos,
            retain: self.retain,
        };
        if let Err(error) = endpoint.send(Command::Send(Frame::with_mqtt(meta, payload))) {
            self.notice = Some(format!("Not sent: {error}."));
            return false;
        }
        self.notice = None;
        self.send.commit();
        true
    }

    /// Takes the events that have arrived.
    pub fn pump(&mut self) {
        let Some(endpoint) = &self.endpoint else {
            return;
        };
        let events: Vec<Event> = endpoint.events().try_iter().collect();
        let mut closed = false;
        for event in events {
            match event {
                Event::Opened => self.state = ConnectionState::Open,
                Event::Rx(frame) => self.record(Direction::Rx, frame.wall, frame.value),
                Event::Tx(frame) => self.record(Direction::Tx, frame.wall, frame.value),
                Event::Status(commdeck_core::Status::Dropped(n)) => {
                    self.notice = Some(format!("{n} events were dropped: the view fell behind."));
                }
                Event::Status(_) => {}
                Event::Error(error) => {
                    tracing::warn!(kind = ?error.kind, %error, "MQTT endpoint error");
                    self.error = Some(error.message);
                }
                Event::Closed => closed = true,
            }
        }
        if closed {
            self.disconnect();
        }
    }

    fn record(&mut self, direction: Direction, wall: jiff::Timestamp, frame: Frame) {
        let Some(meta) = frame.mqtt else {
            return;
        };
        if self.entries.len() == CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(MqttEntry {
            wall,
            direction,
            topic: meta.topic,
            qos: meta.qos,
            retain: meta.retain,
            payload: frame.data,
        });
    }

    /// One row of the message view.
    pub fn row_text(&self, entry: &MqttEntry) -> String {
        let time = entry
            .wall
            .to_zoned_datetime(self.zone.clone())
            .strftime("%H:%M:%S%.3f");
        let arrow = match entry.direction {
            Direction::Rx => "←",
            Direction::Tx => "→",
        };
        let retain = if entry.retain { " R" } else { "" };
        let body = match self.rendering {
            Rendering::Text => visible_text(&entry.payload),
            Rendering::Hex => hex::format(&entry.payload),
        };
        format!(
            "{time} {arrow} {} [QoS {}{retain}] {body}",
            entry.topic,
            entry.qos.level()
        )
    }

    /// Draws the module.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.pump();
        if self.state == ConnectionState::Opening {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }

        egui::Panel::top("mqtt-broker").show(ui, |ui| {
            ui.add_space(4.0);
            self.broker_ui(ui);
            ui.separator();
            self.subscriptions_ui(ui);
            ui.add_space(4.0);
        });

        egui::Panel::bottom("mqtt-publish").show(ui, |ui| {
            ui.add_space(4.0);
            let open = self.state == ConnectionState::Open;
            ui.horizontal(|ui| {
                field(ui, "Topic", &mut self.topic, "sensors/room1/temp", 220.0);
                qos_picker(ui, "mqtt-publish-qos", "QoS", &mut self.qos);
                ui.checkbox(&mut self.retain, "Retain");
            });
            if send_box_ui(ui, &mut self.send, open, "mqtt-line-ending") {
                self.publish_current();
            }
            if let Some(notice) = &self.notice {
                ui.colored_label(ui.visuals().warn_fg_color, notice);
            }
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.rendering, Rendering::Text, "Text");
                ui.selectable_value(&mut self.rendering, Rendering::Hex, "Hex");
                field(ui, "Show topics", &mut self.view_filter, "sensors/#", 180.0);
                if ui.button("Clear").clicked() {
                    self.entries.clear();
                }
            });
            ui.separator();
            let rx = ui.visuals().text_color();
            let tx = ui.visuals().hyperlink_color;
            let rows: Vec<(String, Direction)> = self
                .entries
                .iter()
                .filter(|e| shown(&self.view_filter, &e.topic))
                .map(|e| (self.row_text(e), e.direction))
                .collect();
            let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
            egui::ScrollArea::both()
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show_rows(ui, row_height, rows.len(), |ui, range| {
                    for (text, direction) in &rows[range] {
                        let color = match direction {
                            Direction::Rx => rx,
                            Direction::Tx => tx,
                        };
                        ui.add(
                            egui::Label::new(egui::RichText::new(text).monospace().color(color))
                                .extend(),
                        );
                    }
                });
        });
    }

    fn broker_ui(&mut self, ui: &mut egui::Ui) {
        let editable = self.state == ConnectionState::Closed;
        ui.add_enabled_ui(editable, |ui| {
            ui.horizontal(|ui| {
                field(ui, "Host", &mut self.form.host, "broker.local", 160.0);
                field(ui, "Port", &mut self.form.port, "1883", 60.0);
                field(
                    ui,
                    "Client id",
                    &mut self.form.client_id,
                    "made up if empty",
                    140.0,
                );
            });
            ui.horizontal(|ui| {
                field(ui, "User", &mut self.form.user, "optional", 120.0);
                let label = ui.label("Password");
                ui.add(
                    egui::TextEdit::singleline(&mut self.form.password)
                        .password(true)
                        .desired_width(120.0),
                )
                .labelled_by(label.id);
            });
            if let Err(error) = self.form.to_options() {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
        ui.horizontal(|ui| match self.state {
            ConnectionState::Closed => {
                let valid = self.form.to_options().is_ok();
                if ui
                    .add_enabled(valid, egui::Button::new("Connect"))
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.connect(Arc::new(move || ctx.request_repaint()));
                }
            }
            ConnectionState::Opening => {
                if ui.button("Cancel").clicked() {
                    self.disconnect();
                }
                ui.label("Connecting…");
            }
            ConnectionState::Open => {
                if ui.button("Disconnect").clicked() {
                    self.disconnect();
                }
                ui.label("Connected");
            }
        });
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }

    fn subscriptions_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            field(ui, "Subscribe to", &mut self.new_filter, "sensors/#", 180.0);
            qos_picker(ui, "mqtt-subscribe-qos", "Max QoS", &mut self.new_qos);
            let addable = !self.new_filter.trim().is_empty();
            if ui.add_enabled(addable, egui::Button::new("Add")).clicked() {
                self.add_subscription();
            }
        });
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (i, sub) in self.subscriptions.iter().enumerate() {
                ui.label(format!("{} (QoS {})", sub.filter, sub.qos.level()));
                // A word, not a symbol: egui's default fonts have no "✕" (U+2715).
                if ui
                    .small_button("Remove")
                    .on_hover_text(format!("Unsubscribe from {}", sub.filter))
                    .clicked()
                {
                    remove = Some(i);
                }
            }
        });
        if let Some(i) = remove {
            self.remove_subscription(i);
        }
    }
}

fn field(ui: &mut egui::Ui, label: &str, text: &mut String, hint: &str, width: f32) {
    let label = ui.label(label);
    ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .desired_width(width),
    )
    .labelled_by(label.id);
}

fn qos_picker(ui: &mut egui::Ui, id: &str, label: &str, qos: &mut Qos) {
    egui::ComboBox::new(id, label)
        .selected_text(qos.level().to_string())
        .show_ui(ui, |ui| {
            for level in Qos::ALL {
                ui.selectable_value(qos, level, level.level().to_string());
            }
        });
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::*;

    #[test]
    fn the_form_checks_host_port_and_user() {
        let mut form = BrokerForm::default();
        let options = form.to_options().unwrap();
        assert_eq!((options.host.as_str(), options.port), ("127.0.0.1", 1883));
        assert_eq!(options.credentials, None);

        form.host = "  ".into();
        assert_eq!(form.to_options(), Err(HOST_REQUIRED));
        form.host = "broker".into();
        for bad in ["", "0", "65536", "x"] {
            form.port = bad.into();
            assert_eq!(form.to_options(), Err(BAD_PORT), "{bad}");
        }
        form.port = "8883".into();
        form.password = "pw".into();
        assert_eq!(form.to_options(), Err(USER_REQUIRED));
        form.user = " alice ".into();
        let options = form.to_options().unwrap();
        assert_eq!(
            options.credentials,
            Some(Credentials {
                user: "alice".into(),
                password: "pw".into()
            })
        );
        assert!(!format!("{form:?}").contains("pw"));
    }

    #[test]
    fn topic_filters_match_like_a_broker() {
        assert!(topic_matches("a/+/c", "a/b/c"));
        assert!(!topic_matches("a/+/c", "a/b/d"));
        assert!(!topic_matches("a/+", "a/b/c"));
        assert!(topic_matches("a/#", "a/b/c"));
        assert!(topic_matches("a/#", "a"));
        assert!(topic_matches("#", "anything/at/all"));
        assert!(topic_matches("a/b", "a/b"));
        assert!(!topic_matches("a/b", "a/b/c"));
    }

    #[test]
    fn the_view_filter_is_a_part_or_a_topic_filter() {
        assert!(shown("", "x"));
        assert!(shown("room1", "sensors/room1/temp"));
        assert!(shown("sensors/+/temp", "sensors/room1/temp"));
        assert!(!shown("sensors/+/hum", "sensors/room1/temp"));
    }

    #[test]
    fn subscriptions_are_listed_once_while_disconnected() {
        let mut client = MqttClient {
            new_filter: " a/# ".into(),
            new_qos: Qos::AtLeastOnce,
            ..MqttClient::default()
        };
        assert!(client.add_subscription());
        client.new_filter = "a/#".into();
        assert!(!client.add_subscription(), "a duplicate");
        assert_eq!(
            client.subscriptions,
            vec![Subscription {
                filter: "a/#".into(),
                qos: Qos::AtLeastOnce
            }]
        );
        client.remove_subscription(5);
        client.remove_subscription(0);
        assert!(client.subscriptions.is_empty());
    }

    #[test]
    fn rows_show_topic_qos_retain_and_payload() {
        let mut client = MqttClient {
            zone: jiff::tz::TimeZone::UTC,
            ..MqttClient::default()
        };
        let entry = MqttEntry {
            wall: jiff::Timestamp::UNIX_EPOCH,
            direction: Direction::Rx,
            topic: "t/a".into(),
            qos: Qos::ExactlyOnce,
            retain: true,
            payload: Bytes::from_static(b"hi\n"),
        };
        assert_eq!(
            client.row_text(&entry),
            "00:00:00.000 ← t/a [QoS 2 R] hi\\n"
        );
        client.rendering = Rendering::Hex;
        assert!(client.row_text(&entry).ends_with("[QoS 2 R] 68 69 0A"));
    }

    #[test]
    fn an_invalid_form_disables_connect() {
        let mut client = MqttClient::default();
        client.form.port = "nope".into();
        let harness = Harness::new_ui(|ui| client.ui(ui));
        harness.get_by_label(BAD_PORT);
        assert!(
            harness
                .get_by_label("Connect")
                .accesskit_node()
                .is_disabled()
        );
    }

    #[test]
    fn publishing_needs_a_session_and_a_plain_topic() {
        let mut client = MqttClient::default();
        assert!(!client.publish_current(), "not connected");
        let harness = Harness::new_ui(|ui| client.ui(ui));
        assert!(harness.get_by_label("Send").accesskit_node().is_disabled());
    }
}
