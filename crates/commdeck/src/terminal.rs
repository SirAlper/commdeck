//! The serial terminal: the form, the endpoint it opens, the send box and the receive view.

use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::sync::Arc;

use commdeck_core::{Command, EndpointHandle, Event, Frame, Status, Waker};
use commdeck_serial::{SerialDriver, SerialSpec};

use crate::hex::{self, HexError};
use crate::log::{Direction, Entry, Rendering, TerminalLog, visible_text};
use crate::serial_form::SerialForm;

/// Whether the terminal's port is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    /// No port.
    Closed,
    /// The endpoint thread is opening the port.
    Opening,
    /// The port is open.
    Open,
}

/// How the send box is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    /// UTF-8 text, followed by the line ending.
    Text,
    /// Hex pairs ([`hex::parse`]); no line ending is added.
    Hex,
}

/// What is appended to a line sent in text mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    /// Nothing.
    None,
    /// `\n`.
    Lf,
    /// `\r`.
    Cr,
    /// `\r\n`.
    CrLf,
}

impl LineEnding {
    /// Every line ending, in the order the picker shows them.
    pub const ALL: [LineEnding; 4] = [
        LineEnding::None,
        LineEnding::Lf,
        LineEnding::Cr,
        LineEnding::CrLf,
    ];

    /// The bytes appended.
    pub fn bytes(self) -> &'static [u8] {
        match self {
            LineEnding::None => b"",
            LineEnding::Lf => b"\n",
            LineEnding::Cr => b"\r",
            LineEnding::CrLf => b"\r\n",
        }
    }

    /// The name shown in the picker.
    pub fn name(self) -> &'static str {
        match self {
            LineEnding::None => "None",
            LineEnding::Lf => "LF",
            LineEnding::Cr => "CR",
            LineEnding::CrLf => "CR LF",
        }
    }
}

/// The send box: the line being typed and the lines sent before.
#[derive(Debug, Clone)]
pub struct SendBox {
    /// The line being typed.
    pub text: String,
    /// How it is read.
    pub mode: InputMode,
    /// What text mode appends.
    pub line_ending: LineEnding,
    history: VecDeque<String>,
    cursor: Option<usize>,
}

impl Default for SendBox {
    fn default() -> Self {
        Self {
            text: String::new(),
            mode: InputMode::Text,
            line_ending: LineEnding::CrLf,
            history: VecDeque::new(),
            cursor: None,
        }
    }
}

impl SendBox {
    /// How many sent lines are kept.
    pub const HISTORY: usize = 50;

    /// The bytes the current line sends.
    ///
    /// # Errors
    ///
    /// In hex mode, if the line is not valid hex.
    pub fn payload(&self) -> Result<Vec<u8>, HexError> {
        match self.mode {
            InputMode::Text => {
                let mut bytes = self.text.as_bytes().to_vec();
                bytes.extend_from_slice(self.line_ending.bytes());
                Ok(bytes)
            }
            InputMode::Hex => hex::parse(&self.text),
        }
    }

    /// Records the current line in the history and clears it.
    pub fn commit(&mut self) {
        let line = std::mem::take(&mut self.text);
        self.cursor = None;
        if line.is_empty() || self.history.back() == Some(&line) {
            return;
        }
        if self.history.len() == Self::HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(line);
    }

    /// The lines sent, oldest first.
    pub fn history(&self) -> impl Iterator<Item = &str> {
        self.history.iter().map(String::as_str)
    }

    /// Shows the previous line of the history (Up).
    pub fn history_up(&mut self) {
        let next = match self.cursor {
            None => self.history.len().checked_sub(1),
            Some(i) => Some(i.saturating_sub(1)),
        };
        if let Some(i) = next {
            self.cursor = Some(i);
            self.text = self.history[i].clone();
        }
    }

    /// Shows the next line of the history, or an empty line after the newest (Down).
    pub fn history_down(&mut self) {
        match self.cursor {
            Some(i) if i + 1 < self.history.len() => {
                self.cursor = Some(i + 1);
                self.text = self.history[i + 1].clone();
            }
            Some(_) => {
                self.cursor = None;
                self.text.clear();
            }
            None => {}
        }
    }
}

/// Where each log entry starts in the receive view: one row per entry as text, one row
/// per [`hex::DUMP_WIDTH`] bytes as a hex dump.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowIndex {
    starts: Vec<usize>,
    total: usize,
}

impl RowIndex {
    /// Indexes `entries` as drawn with `rendering`.
    pub fn build<'a>(entries: impl IntoIterator<Item = &'a Entry>, rendering: Rendering) -> Self {
        let mut index = RowIndex::default();
        for entry in entries {
            index.starts.push(index.total);
            index.total += match rendering {
                Rendering::Text => 1,
                Rendering::Hex => entry.data.len().div_ceil(hex::DUMP_WIDTH).max(1),
            };
        }
        index
    }

    /// The number of rows.
    pub fn total(&self) -> usize {
        self.total
    }

    /// The entry a row belongs to and the row's place within that entry.
    pub fn locate(&self, row: usize) -> Option<(usize, usize)> {
        if row >= self.total {
            return None;
        }
        let entry = self.starts.partition_point(|&start| start <= row) - 1;
        Some((entry, row - self.starts[entry]))
    }
}

/// The serial terminal module.
pub struct SerialTerminal {
    /// The port settings.
    pub form: SerialForm,
    /// The send box.
    pub send: SendBox,
    /// What was sent and received.
    pub log: TerminalLog,
    /// How the receive view and the saved log show data.
    pub rendering: Rendering,
    /// Whether the receive view shows timestamps.
    pub timestamps: bool,
    endpoint: Option<EndpointHandle>,
    state: ConnectionState,
    error: Option<String>,
    notice: Option<String>,
    dropped_events: u64,
    zone: jiff::tz::TimeZone,
}

impl Default for SerialTerminal {
    fn default() -> Self {
        Self {
            form: SerialForm::default(),
            send: SendBox::default(),
            log: TerminalLog::new(TerminalLog::DEFAULT_CAPACITY),
            rendering: Rendering::Text,
            timestamps: true,
            endpoint: None,
            state: ConnectionState::Closed,
            error: None,
            notice: None,
            dropped_events: 0,
            zone: jiff::tz::TimeZone::system(),
        }
    }
}

impl std::fmt::Debug for SerialTerminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SerialTerminal")
            .field("state", &self.state)
            .field("error", &self.error)
            .field("entries", &self.log.entries().len())
            .finish_non_exhaustive()
    }
}

impl SerialTerminal {
    /// Whether the port is open.
    pub fn state(&self) -> ConnectionState {
        self.state
    }

    /// The last error from the port, with the backend's text.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The last note about the send box or the log (a hex error, a failed save, dropped events).
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Opens the port the form describes on its own endpoint thread; `waker` is called
    /// whenever events arrive. Returns `false` if the form is not valid or a port is open.
    pub fn open(&mut self, waker: Waker) -> bool {
        if self.state != ConnectionState::Closed {
            return false;
        }
        let Ok(config) = self.form.to_config() else {
            return false;
        };
        tracing::info!(path = %config.path, baud = config.baud_rate, "opening serial port");
        let spec = SerialSpec {
            config,
            backend: self.form.backend,
        };
        self.endpoint = Some(commdeck_core::spawn::<SerialDriver>(spec, waker));
        self.state = ConnectionState::Opening;
        self.error = None;
        true
    }

    /// Closes the port and waits for its thread to end.
    pub fn close(&mut self) {
        if let Some(endpoint) = self.endpoint.take() {
            endpoint.close_and_join();
            tracing::info!("serial port closed");
        }
        self.pump_closed();
    }

    /// Sends the send box's line and records it in the history. Returns whether it was sent.
    pub fn send_current(&mut self) -> bool {
        let Some(endpoint) = &self.endpoint else {
            return false;
        };
        let payload = match self.send.payload() {
            Ok(payload) => payload,
            Err(error) => {
                self.notice = Some(format!("Not sent: {error}."));
                return false;
            }
        };
        if payload.is_empty() {
            return false;
        }
        if let Err(error) = endpoint.send(Command::Send(Frame::new(payload))) {
            self.notice = Some(format!("Not sent: {error}."));
            return false;
        }
        self.notice = None;
        self.send.commit();
        true
    }

    /// Takes the events that have arrived from the endpoint.
    pub fn pump(&mut self) {
        let Some(endpoint) = &self.endpoint else {
            return;
        };
        let events: Vec<Event> = endpoint.events().try_iter().collect();
        let mut closed = false;
        for event in events {
            match event {
                Event::Opened => self.state = ConnectionState::Open,
                Event::Rx(chunk) => self.record(Direction::Rx, chunk),
                Event::Tx(chunk) => self.record(Direction::Tx, chunk),
                Event::Status(Status::Dropped(n)) => {
                    self.dropped_events += n;
                    self.notice = Some(format!(
                        "{} events were dropped: the view fell behind.",
                        self.dropped_events
                    ));
                }
                Event::Error(error) => {
                    tracing::warn!(kind = ?error.kind, %error, "serial endpoint error");
                    self.error = Some(error.message);
                }
                Event::Closed => closed = true,
            }
        }
        if closed {
            if let Some(endpoint) = self.endpoint.take() {
                endpoint.close_and_join();
            }
            self.pump_closed();
        }
    }

    fn pump_closed(&mut self) {
        self.state = ConnectionState::Closed;
    }

    fn record(&mut self, direction: Direction, chunk: commdeck_core::Stamped<Frame>) {
        self.log.push(Entry {
            wall: chunk.wall,
            direction,
            data: chunk.value.data,
        });
    }

    /// Writes the log to `path`, one line per entry, as the receive view shows it.
    ///
    /// # Errors
    ///
    /// If the file cannot be created or written.
    pub fn save_log_to(&self, path: &Path) -> io::Result<()> {
        let mut file = io::BufWriter::new(std::fs::File::create(path)?);
        self.log.write_to(&mut file, self.rendering, &self.zone)?;
        io::Write::flush(&mut file)
    }

    /// Draws the terminal.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.pump();

        egui::Panel::top("serial-settings").show(ui, |ui| {
            ui.add_space(4.0);
            self.form.ui(ui, self.state == ConnectionState::Closed);
            ui.horizontal(|ui| match self.state {
                ConnectionState::Closed => {
                    let valid = self.form.to_config().is_ok();
                    if ui.add_enabled(valid, egui::Button::new("Open")).clicked() {
                        let ctx = ui.ctx().clone();
                        self.open(Arc::new(move || ctx.request_repaint()));
                    }
                }
                ConnectionState::Opening => {
                    ui.add_enabled(false, egui::Button::new("Opening…"));
                }
                ConnectionState::Open => {
                    if ui.button("Close").clicked() {
                        self.close();
                    }
                    ui.label(format!("Open: {}", self.form.path.trim()));
                }
            });
            if let Some(error) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            ui.add_space(4.0);
        });

        egui::Panel::bottom("serial-send").show(ui, |ui| {
            ui.add_space(4.0);
            self.send_ui(ui);
            if let Some(notice) = &self.notice {
                ui.colored_label(ui.visuals().warn_fg_color, notice);
            }
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.rendering, Rendering::Text, "Text");
                ui.selectable_value(&mut self.rendering, Rendering::Hex, "Hex");
                ui.checkbox(&mut self.timestamps, "Timestamps");
                if ui.button("Clear").clicked() {
                    self.log.clear();
                }
                if ui.button("Save log…").clicked() {
                    self.save_log_dialog();
                }
                if self.log.dropped() > 0 {
                    ui.label(format!("{} oldest entries dropped", self.log.dropped()));
                }
            });
            ui.separator();
            self.receive_ui(ui);
        });
    }

    fn send_ui(&mut self, ui: &mut egui::Ui) {
        let open = self.state == ConnectionState::Open;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.send.mode, InputMode::Text, "Text");
            ui.selectable_value(&mut self.send.mode, InputMode::Hex, "Hex");
            ui.add_enabled_ui(self.send.mode == InputMode::Text, |ui| {
                egui::ComboBox::new("serial-line-ending", "Line ending")
                    .selected_text(self.send.line_ending.name())
                    .show_ui(ui, |ui| {
                        for ending in LineEnding::ALL {
                            ui.selectable_value(&mut self.send.line_ending, ending, ending.name());
                        }
                    });
            });
            let hint = match self.send.mode {
                InputMode::Text => "Type a line; Enter sends",
                InputMode::Hex => "48 65 6C 6C 6F",
            };
            let edit = ui.add_enabled(
                open,
                egui::TextEdit::singleline(&mut self.send.text)
                    .hint_text(hint)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(ui.available_width() - 60.0),
            );
            if edit.has_focus() {
                if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                    self.send.history_up();
                }
                if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                    self.send.history_down();
                }
            }
            let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add_enabled(open, egui::Button::new("Send")).clicked() || entered {
                self.send_current();
                edit.request_focus();
            }
        });
    }

    fn receive_ui(&mut self, ui: &mut egui::Ui) {
        let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
        let rx = ui.visuals().text_color();
        let tx = ui.visuals().hyperlink_color;
        let index = match self.rendering {
            Rendering::Text => None,
            Rendering::Hex => Some(RowIndex::build(self.log.entries(), Rendering::Hex)),
        };
        let total = index
            .as_ref()
            .map_or(self.log.entries().len(), RowIndex::total);
        egui::ScrollArea::both()
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show_rows(ui, row_height, total, |ui, rows| {
                for row in rows {
                    let (entry_at, part) = match &index {
                        None => (row, 0),
                        Some(index) => match index.locate(row) {
                            Some(found) => found,
                            None => continue,
                        },
                    };
                    let Some(entry) = self.log.entries().get(entry_at) else {
                        continue;
                    };
                    let body = match self.rendering {
                        Rendering::Text => visible_text(&entry.data),
                        Rendering::Hex => {
                            let start = part * hex::DUMP_WIDTH;
                            let end = (start + hex::DUMP_WIDTH).min(entry.data.len());
                            hex::dump_line(start, &entry.data[start.min(end)..end])
                        }
                    };
                    let arrow = match entry.direction {
                        Direction::Rx => "←",
                        Direction::Tx => "→",
                    };
                    let line = if self.timestamps && part == 0 {
                        let time = entry
                            .wall
                            .to_zoned_datetime(self.zone.clone())
                            .strftime("%H:%M:%S%.3f");
                        format!("{time} {arrow} {body}")
                    } else if self.timestamps {
                        format!("{:14}{body}", "")
                    } else {
                        format!("{arrow} {body}")
                    };
                    let color = match entry.direction {
                        Direction::Rx => rx,
                        Direction::Tx => tx,
                    };
                    ui.add(
                        egui::Label::new(egui::RichText::new(line).monospace().color(color))
                            .extend(),
                    );
                }
            });
    }

    fn save_log_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("commdeck-serial.log")
            .add_filter("Text", &["log", "txt"])
            .save_file()
        else {
            return;
        };
        self.notice = match self.save_log_to(&path) {
            Ok(()) => Some(format!(
                "Saved {} entries to {}.",
                self.log.entries().len(),
                path.display()
            )),
            Err(error) => Some(format!(
                "Saving the log to {} failed: {error}.",
                path.display()
            )),
        };
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;

    use super::*;

    #[test]
    fn text_mode_appends_the_line_ending() {
        let mut send = SendBox {
            text: "AT".to_owned(),
            ..SendBox::default()
        };
        assert_eq!(send.payload().unwrap(), b"AT\r\n");
        send.line_ending = LineEnding::None;
        assert_eq!(send.payload().unwrap(), b"AT");
        send.line_ending = LineEnding::Lf;
        assert_eq!(send.payload().unwrap(), b"AT\n");
    }

    #[test]
    fn hex_mode_parses_and_adds_no_line_ending() {
        let mut send = SendBox {
            text: "41 54".to_owned(),
            mode: InputMode::Hex,
            ..SendBox::default()
        };
        assert_eq!(send.payload().unwrap(), b"AT");
        send.text = "4".to_owned();
        assert_eq!(send.payload(), Err(HexError::OddLength { at: 0 }));
    }

    #[test]
    fn history_walks_back_and_forth() {
        let mut send = SendBox::default();
        for line in ["one", "two", "two", "", "three"] {
            send.text = line.to_owned();
            send.commit();
        }
        assert_eq!(send.history().collect::<Vec<_>>(), ["one", "two", "three"]);
        assert!(send.text.is_empty());
        send.history_up();
        assert_eq!(send.text, "three");
        send.history_up();
        send.history_up();
        send.history_up();
        assert_eq!(send.text, "one");
        send.history_down();
        assert_eq!(send.text, "two");
        send.history_down();
        send.history_down();
        assert_eq!(send.text, "");
        send.history_down();
        assert_eq!(send.text, "");
    }

    #[test]
    fn history_keeps_the_last_50_lines() {
        let mut send = SendBox::default();
        for i in 0..60 {
            send.text = i.to_string();
            send.commit();
        }
        let history: Vec<_> = send.history().collect();
        assert_eq!(history.len(), SendBox::HISTORY);
        assert_eq!(history[0], "10");
        assert_eq!(history[49], "59");
    }

    fn entry(len: usize) -> Entry {
        Entry {
            wall: jiff::Timestamp::UNIX_EPOCH,
            direction: Direction::Rx,
            data: Bytes::from(vec![0u8; len]),
        }
    }

    #[test]
    fn rows_are_one_per_entry_as_text_and_per_16_bytes_as_hex() {
        let entries = [entry(5), entry(16), entry(17), entry(0)];
        assert_eq!(RowIndex::build(&entries, Rendering::Text).total(), 4);
        let index = RowIndex::build(&entries, Rendering::Hex);
        assert_eq!(index.total(), 1 + 1 + 2 + 1);
        assert_eq!(index.locate(0), Some((0, 0)));
        assert_eq!(index.locate(1), Some((1, 0)));
        assert_eq!(index.locate(2), Some((2, 0)));
        assert_eq!(index.locate(3), Some((2, 1)));
        assert_eq!(index.locate(4), Some((3, 0)));
        assert_eq!(index.locate(5), None);
        assert_eq!(RowIndex::build(&[], Rendering::Hex).locate(0), None);
    }

    #[test]
    fn an_invalid_form_does_not_open() {
        let mut terminal = SerialTerminal::default();
        assert!(!terminal.open(Arc::new(|| {})));
        assert_eq!(terminal.state(), ConnectionState::Closed);
    }

    #[test]
    fn sending_without_a_port_does_nothing() {
        let mut terminal = SerialTerminal::default();
        terminal.send.text = "AT".to_owned();
        assert!(!terminal.send_current());
        assert_eq!(terminal.send.text, "AT");
    }
}
