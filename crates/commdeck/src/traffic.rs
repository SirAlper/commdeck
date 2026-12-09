//! What the terminal and the network tool share: the send box and the traffic view.

use std::collections::VecDeque;
use std::io;
use std::path::Path;

use crate::hex::{self, HexError};
use crate::log::{Direction, Entry, Rendering, TerminalLog, visible_text};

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

/// How the traffic view and the saved log show data.
#[derive(Debug, Clone)]
pub struct TrafficView {
    /// Text or hex dump.
    pub rendering: Rendering,
    /// Whether rows start with the time.
    pub timestamps: bool,
    zone: jiff::tz::TimeZone,
}

impl Default for TrafficView {
    fn default() -> Self {
        Self {
            rendering: Rendering::Text,
            timestamps: true,
            zone: jiff::tz::TimeZone::system(),
        }
    }
}

impl TrafficView {
    /// Writes `log` to `path`, one line per entry, as the view shows it.
    ///
    /// # Errors
    ///
    /// If the file cannot be created or written.
    pub fn save_to(&self, log: &TerminalLog, path: &Path) -> io::Result<()> {
        let mut file = io::BufWriter::new(std::fs::File::create(path)?);
        log.write_to(&mut file, self.rendering, &self.zone)?;
        io::Write::flush(&mut file)
    }

    /// Text/Hex, timestamps, Clear and "Save log…" (a dialog suggesting `file_name`).
    /// Returns a note to show after a save.
    pub fn toolbar_ui(
        &mut self,
        ui: &mut egui::Ui,
        log: &mut TerminalLog,
        file_name: &str,
    ) -> Option<String> {
        let mut notice = None;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.rendering, Rendering::Text, "Text");
            ui.selectable_value(&mut self.rendering, Rendering::Hex, "Hex");
            ui.checkbox(&mut self.timestamps, "Timestamps");
            if ui.button("Clear").clicked() {
                log.clear();
            }
            if ui.button("Save log…").clicked() {
                notice = self.save_dialog(log, file_name);
            }
            if log.dropped() > 0 {
                ui.label(format!("{} oldest entries dropped", log.dropped()));
            }
        });
        notice
    }

    fn save_dialog(&self, log: &TerminalLog, file_name: &str) -> Option<String> {
        let path = rfd::FileDialog::new()
            .set_file_name(file_name)
            .add_filter("Text", &["log", "txt"])
            .save_file()?;
        Some(match self.save_to(log, &path) {
            Ok(()) => format!(
                "Saved {} entries to {}.",
                log.entries().len(),
                path.display()
            ),
            Err(error) => format!("Saving the log to {} failed: {error}.", path.display()),
        })
    }

    /// The traffic, newest at the bottom; only visible rows are laid out.
    pub fn log_ui(&self, ui: &mut egui::Ui, log: &TerminalLog) {
        let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
        let rx = ui.visuals().text_color();
        let tx = ui.visuals().hyperlink_color;
        let index = match self.rendering {
            Rendering::Text => None,
            Rendering::Hex => Some(RowIndex::build(log.entries(), Rendering::Hex)),
        };
        let total = index.as_ref().map_or(log.entries().len(), RowIndex::total);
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
                    let Some(entry) = log.entries().get(entry_at) else {
                        continue;
                    };
                    let color = match entry.direction {
                        Direction::Rx => rx,
                        Direction::Tx => tx,
                    };
                    let line = row_text(
                        entry,
                        part,
                        self.rendering,
                        self.timestamps.then_some(&self.zone),
                    );
                    ui.add(
                        egui::Label::new(egui::RichText::new(line).monospace().color(color))
                            .extend(),
                    );
                }
            });
    }
}

/// One row of the traffic view: part `part` of `entry` (always 0 as text), with the time
/// (in `zone`, if given), the direction and the peer on the entry's first row.
pub fn row_text(
    entry: &Entry,
    part: usize,
    rendering: Rendering,
    zone: Option<&jiff::tz::TimeZone>,
) -> String {
    let body = match rendering {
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
    let mut head = String::new();
    if let Some(zone) = zone {
        head.push_str(
            &entry
                .wall
                .to_zoned_datetime(zone.clone())
                .strftime("%H:%M:%S%.3f")
                .to_string(),
        );
        head.push(' ');
    }
    head.push_str(arrow);
    if let Some(peer) = entry.peer {
        head.push(' ');
        head.push_str(&peer.to_string());
    }
    if part == 0 {
        format!("{head} {body}")
    } else {
        format!("{:width$} {body}", "", width = head.chars().count())
    }
}

/// The send box: text/hex, line ending, the line, and Send. `enabled` while the endpoint is
/// open. Returns whether the user asked to send (Send or Enter).
pub fn send_box_ui(ui: &mut egui::Ui, send: &mut SendBox, enabled: bool, id: &str) -> bool {
    let mut requested = false;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut send.mode, InputMode::Text, "Text");
        ui.selectable_value(&mut send.mode, InputMode::Hex, "Hex");
        ui.add_enabled_ui(send.mode == InputMode::Text, |ui| {
            egui::ComboBox::new(id, "Line ending")
                .selected_text(send.line_ending.name())
                .show_ui(ui, |ui| {
                    for ending in LineEnding::ALL {
                        ui.selectable_value(&mut send.line_ending, ending, ending.name());
                    }
                });
        });
        let hint = match send.mode {
            InputMode::Text => "Type a line; Enter sends",
            InputMode::Hex => "48 65 6C 6C 6F",
        };
        let edit = ui.add_enabled(
            enabled,
            egui::TextEdit::singleline(&mut send.text)
                .hint_text(hint)
                .font(egui::TextStyle::Monospace)
                .desired_width(ui.available_width() - 60.0),
        );
        if edit.has_focus() {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                send.history_up();
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                send.history_down();
            }
        }
        let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ui.add_enabled(enabled, egui::Button::new("Send")).clicked() || entered {
            requested = true;
            edit.request_focus();
        }
    });
    requested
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
            peer: None,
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
    fn rows_show_time_direction_and_peer() {
        let zone = jiff::tz::TimeZone::UTC;
        let mut e = entry(20);
        e.data = Bytes::from_static(b"OK\r\n");
        assert_eq!(
            row_text(&e, 0, Rendering::Text, Some(&zone)),
            r"00:00:00.000 ← OK\r\n"
        );
        assert_eq!(row_text(&e, 0, Rendering::Text, None), r"← OK\r\n");
        e.peer = Some("127.0.0.1:5000".parse().unwrap());
        e.direction = Direction::Tx;
        assert_eq!(
            row_text(&e, 0, Rendering::Text, None),
            r"→ 127.0.0.1:5000 OK\r\n"
        );
        e.data = Bytes::from(vec![0x41; 20]);
        let second = row_text(&e, 1, Rendering::Hex, None);
        let head = "→ 127.0.0.1:5000";
        assert!(
            second.starts_with(&format!(
                "{} 0010  41 41 41 41",
                " ".repeat(head.chars().count())
            )),
            "{second}"
        );
    }
}
