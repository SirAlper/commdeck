//! The serial terminal: the form, the endpoint it opens, the send box and the receive view.

use std::io;
use std::path::Path;
use std::sync::Arc;

use commdeck_core::{Command, EndpointHandle, Event, Frame, Status, Waker};
use commdeck_serial::{SerialDriver, SerialSpec};

use crate::log::{Direction, Entry, TerminalLog};
use crate::serial_form::SerialForm;
use crate::traffic::{SendBox, TrafficView, send_box_ui};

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

/// The serial terminal module.
pub struct SerialTerminal {
    /// The port settings.
    pub form: SerialForm,
    /// The send box.
    pub send: SendBox,
    /// What was sent and received.
    pub log: TerminalLog,
    /// How the receive view and the saved log show data.
    pub view: TrafficView,
    endpoint: Option<EndpointHandle>,
    state: ConnectionState,
    error: Option<String>,
    notice: Option<String>,
    dropped_events: u64,
}

impl Default for SerialTerminal {
    fn default() -> Self {
        Self {
            form: SerialForm::default(),
            send: SendBox::default(),
            log: TerminalLog::new(TerminalLog::DEFAULT_CAPACITY),
            view: TrafficView::default(),
            endpoint: None,
            state: ConnectionState::Closed,
            error: None,
            notice: None,
            dropped_events: 0,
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
                Event::Status(
                    Status::Bound(_) | Status::PeerConnected(_) | Status::PeerDisconnected(_),
                ) => {}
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
            peer: chunk.value.peer,
        });
    }

    /// Writes the log to `path`, one line per entry, as the receive view shows it.
    ///
    /// # Errors
    ///
    /// If the file cannot be created or written.
    pub fn save_log_to(&self, path: &Path) -> io::Result<()> {
        self.view.save_to(&self.log, path)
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
            let open = self.state == ConnectionState::Open;
            if send_box_ui(ui, &mut self.send, open, "serial-line-ending") {
                self.send_current();
            }
            if let Some(notice) = &self.notice {
                ui.colored_label(ui.visuals().warn_fg_color, notice);
            }
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(notice) = self
                .view
                .toolbar_ui(ui, &mut self.log, "commdeck-serial.log")
            {
                self.notice = Some(notice);
            }
            ui.separator();
            self.view.log_ui(ui, &self.log);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
