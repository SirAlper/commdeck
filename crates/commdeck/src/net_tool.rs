//! The TCP/UDP tool: start a TCP server, a TCP client or a UDP socket with one click, see
//! the peers, send and receive with the terminal's send box and traffic view.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use commdeck_core::net::{
    TcpClientDriver, TcpClientSpec, TcpServerDriver, TcpServerSpec, UdpDriver, UdpSpec,
};
use commdeck_core::{Command, EndpointHandle, Event, Frame, Stamped, Status, Waker};

use crate::log::{Direction, Entry, TerminalLog};
use crate::terminal::ConnectionState;
use crate::traffic::{SendBox, TrafficView, send_box_ui};

/// Which endpoint the tool runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetMode {
    /// A TCP server with any number of clients.
    TcpServer,
    /// A TCP client.
    TcpClient,
    /// A UDP socket.
    Udp,
}

impl NetMode {
    /// Every mode, in the order the picker shows them.
    pub const ALL: [NetMode; 3] = [NetMode::TcpServer, NetMode::TcpClient, NetMode::Udp];

    /// The name shown in the picker.
    pub fn name(self) -> &'static str {
        match self {
            NetMode::TcpServer => "TCP server",
            NetMode::TcpClient => "TCP client",
            NetMode::Udp => "UDP",
        }
    }
}

/// The text shown under an address that is not `ip:port`.
pub const BAD_ADDRESS: &str = "Enter an address like 0.0.0.0:9000 or [::1]:9000.";
/// The text shown under a remote that is not `host:port`.
pub const BAD_REMOTE: &str = "Enter host:port, e.g. 127.0.0.1:9000 or example.com:80.";

/// What the tool is started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetSpec {
    /// A TCP server.
    TcpServer(TcpServerSpec),
    /// A TCP client.
    TcpClient(TcpClientSpec),
    /// A UDP socket.
    Udp(UdpSpec),
}

/// The tool's fields, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetForm {
    /// The mode.
    pub mode: NetMode,
    /// The server's listening address.
    pub server_bind: String,
    /// The client's `host:port`.
    pub client_remote: String,
    /// The UDP socket's local address.
    pub udp_bind: String,
    /// Where UDP frames go when no peer is picked (may be empty).
    pub udp_remote: String,
}

impl Default for NetForm {
    fn default() -> Self {
        Self {
            mode: NetMode::TcpServer,
            server_bind: "0.0.0.0:9000".to_owned(),
            client_remote: "127.0.0.1:9000".to_owned(),
            udp_bind: "0.0.0.0:9001".to_owned(),
            udp_remote: String::new(),
        }
    }
}

impl NetForm {
    /// The spec the form describes.
    ///
    /// # Errors
    ///
    /// The text to show under the field that is not valid.
    pub fn to_spec(&self) -> Result<NetSpec, &'static str> {
        match self.mode {
            NetMode::TcpServer => {
                let bind = self.server_bind.trim().parse().map_err(|_| BAD_ADDRESS)?;
                Ok(NetSpec::TcpServer(TcpServerSpec { bind }))
            }
            NetMode::TcpClient => {
                let remote = self.client_remote.trim();
                let valid = remote.rsplit_once(':').is_some_and(|(host, port)| {
                    !host.is_empty() && port.parse::<u16>().is_ok_and(|p| p != 0)
                });
                if !valid {
                    return Err(BAD_REMOTE);
                }
                Ok(NetSpec::TcpClient(TcpClientSpec::new(remote)))
            }
            NetMode::Udp => {
                let bind = self.udp_bind.trim().parse().map_err(|_| BAD_ADDRESS)?;
                let remote = self.udp_remote.trim();
                let default_peer = if remote.is_empty() {
                    None
                } else {
                    Some(remote.parse().map_err(|_| BAD_ADDRESS)?)
                };
                Ok(NetSpec::Udp(UdpSpec { bind, default_peer }))
            }
        }
    }
}

/// The TCP/UDP tool.
pub struct NetTool {
    /// The fields.
    pub form: NetForm,
    /// The send box.
    pub send: SendBox,
    /// What was sent and received.
    pub log: TerminalLog,
    /// How the traffic is shown and saved.
    pub view: TrafficView,
    /// Where the next frame goes: a peer, or `None` for every client (server) / the remote
    /// address (UDP).
    pub target: Option<SocketAddr>,
    endpoint: Option<EndpointHandle>,
    running: Option<NetMode>,
    state: ConnectionState,
    bound: Option<SocketAddr>,
    peers: Vec<SocketAddr>,
    error: Option<String>,
    notice: Option<String>,
}

impl Default for NetTool {
    fn default() -> Self {
        Self {
            form: NetForm::default(),
            send: SendBox::default(),
            log: TerminalLog::new(TerminalLog::DEFAULT_CAPACITY),
            view: TrafficView::default(),
            target: None,
            endpoint: None,
            running: None,
            state: ConnectionState::Closed,
            bound: None,
            peers: Vec::new(),
            error: None,
            notice: None,
        }
    }
}

impl std::fmt::Debug for NetTool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetTool")
            .field("state", &self.state)
            .field("bound", &self.bound)
            .field("peers", &self.peers)
            .field("error", &self.error)
            .field("entries", &self.log.entries().len())
            .finish_non_exhaustive()
    }
}

impl NetTool {
    /// Whether the endpoint runs.
    pub fn state(&self) -> ConnectionState {
        self.state
    }

    /// The local address the server or UDP socket is bound to.
    pub fn bound(&self) -> Option<SocketAddr> {
        self.bound
    }

    /// The server's connected clients, the client's server, or the UDP senders seen.
    pub fn peers(&self) -> &[SocketAddr] {
        &self.peers
    }

    /// The last error, with the system's text.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Starts the endpoint the form describes. Returns `false` if the form is not valid or
    /// one is running.
    pub fn start(&mut self, waker: Waker) -> bool {
        if self.state != ConnectionState::Closed {
            return false;
        }
        let Ok(spec) = self.form.to_spec() else {
            return false;
        };
        self.endpoint = Some(match spec {
            NetSpec::TcpServer(spec) => commdeck_core::spawn::<TcpServerDriver>(spec, waker),
            NetSpec::TcpClient(spec) => commdeck_core::spawn::<TcpClientDriver>(spec, waker),
            NetSpec::Udp(spec) => commdeck_core::spawn::<UdpDriver>(spec, waker),
        });
        self.running = Some(self.form.mode);
        self.state = ConnectionState::Opening;
        self.error = None;
        self.bound = None;
        self.peers.clear();
        self.target = None;
        true
    }

    /// Stops the endpoint and waits for its thread; its port is free afterwards.
    pub fn stop(&mut self) {
        if let Some(endpoint) = self.endpoint.take() {
            endpoint.close_and_join();
        }
        self.closed();
    }

    fn closed(&mut self) {
        self.state = ConnectionState::Closed;
        self.running = None;
        self.peers.clear();
        self.target = None;
    }

    /// Sends the send box's line to the target. Returns whether it was sent.
    pub fn send_current(&mut self) -> bool {
        let Some(endpoint) = &self.endpoint else {
            return false;
        };
        let payload = match self.send.payload() {
            Ok(payload) if !payload.is_empty() => payload,
            Ok(_) => return false,
            Err(error) => {
                self.notice = Some(format!("Not sent: {error}."));
                return false;
            }
        };
        let frame = match self.target {
            Some(peer) => Frame::with_peer(peer, payload),
            None => Frame::new(payload),
        };
        if let Err(error) = endpoint.send(Command::Send(frame)) {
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
                Event::Rx(chunk) => {
                    if self.running == Some(NetMode::Udp)
                        && let Some(peer) = chunk.value.peer
                        && !self.peers.contains(&peer)
                    {
                        self.peers.push(peer);
                    }
                    self.record(Direction::Rx, chunk);
                }
                Event::Tx(chunk) => self.record(Direction::Tx, chunk),
                Event::Status(Status::Bound(addr)) => self.bound = Some(addr),
                Event::Status(Status::PeerConnected(peer)) => {
                    if !self.peers.contains(&peer) {
                        self.peers.push(peer);
                    }
                }
                Event::Status(Status::PeerDisconnected(peer)) => {
                    self.peers.retain(|p| *p != peer);
                    if self.target == Some(peer) {
                        self.target = None;
                    }
                }
                Event::Status(Status::Dropped(n)) => {
                    self.notice = Some(format!("{n} events were dropped: the view fell behind."));
                }
                Event::Error(error) => {
                    tracing::warn!(kind = ?error.kind, %error, "network endpoint error");
                    self.error = Some(error.message);
                }
                Event::Closed => closed = true,
            }
        }
        if closed {
            if let Some(endpoint) = self.endpoint.take() {
                endpoint.close_and_join();
            }
            self.closed();
        }
    }

    fn record(&mut self, direction: Direction, chunk: Stamped<Frame>) {
        let peer = chunk.value.peer.or(match (direction, self.running) {
            (Direction::Tx, Some(NetMode::TcpClient)) => self.peers.first().copied(),
            _ => None,
        });
        self.log.push(Entry {
            wall: chunk.wall,
            direction,
            data: chunk.value.data,
            peer,
        });
    }

    /// Writes the log to `path`, as the view shows it.
    ///
    /// # Errors
    ///
    /// If the file cannot be created or written.
    pub fn save_log_to(&self, path: &Path) -> std::io::Result<()> {
        self.view.save_to(&self.log, path)
    }

    /// Draws the tool.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.pump();
        if self.state == ConnectionState::Opening {
            // A connect can take a while; keep the button's label current.
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }

        egui::Panel::top("net-settings").show(ui, |ui| {
            ui.add_space(4.0);
            let editable = self.state == ConnectionState::Closed;
            ui.add_enabled_ui(editable, |ui| {
                ui.horizontal(|ui| {
                    for mode in NetMode::ALL {
                        ui.selectable_value(&mut self.form.mode, mode, mode.name());
                    }
                });
                let error = self.form.to_spec().err();
                ui.horizontal(|ui| match self.form.mode {
                    NetMode::TcpServer => {
                        address(ui, "Listen on", &mut self.form.server_bind, "0.0.0.0:9000")
                    }
                    NetMode::TcpClient => {
                        address(ui, "Remote", &mut self.form.client_remote, "127.0.0.1:9000")
                    }
                    NetMode::Udp => {
                        address(ui, "Bind", &mut self.form.udp_bind, "0.0.0.0:9001");
                        address(
                            ui,
                            "Remote (optional)",
                            &mut self.form.udp_remote,
                            "127.0.0.1:9002",
                        );
                    }
                });
                if let Some(error) = error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
            });
            ui.horizontal(|ui| {
                match self.state {
                    ConnectionState::Closed => {
                        if ui
                            .add_enabled(self.form.to_spec().is_ok(), egui::Button::new("Start"))
                            .clicked()
                        {
                            let ctx = ui.ctx().clone();
                            self.start(Arc::new(move || ctx.request_repaint()));
                        }
                    }
                    ConnectionState::Opening => {
                        if ui.button("Cancel").clicked() {
                            self.stop();
                        }
                        ui.label("Starting…");
                    }
                    ConnectionState::Open => {
                        if ui.button("Stop").clicked() {
                            self.stop();
                        }
                    }
                }
                if let Some(status) = self.status_text() {
                    ui.label(status);
                }
            });
            if self.state == ConnectionState::Open {
                self.target_ui(ui);
            }
            if let Some(error) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            ui.add_space(4.0);
        });

        egui::Panel::bottom("net-send").show(ui, |ui| {
            ui.add_space(4.0);
            if send_box_ui(
                ui,
                &mut self.send,
                self.state == ConnectionState::Open,
                "net-line-ending",
            ) {
                self.send_current();
            }
            if let Some(notice) = &self.notice {
                ui.colored_label(ui.visuals().warn_fg_color, notice);
            }
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(notice) = self.view.toolbar_ui(ui, &mut self.log, "commdeck-net.log") {
                self.notice = Some(notice);
            }
            ui.separator();
            self.view.log_ui(ui, &self.log);
        });
    }

    fn status_text(&self) -> Option<String> {
        match (self.running?, self.state) {
            (_, ConnectionState::Closed | ConnectionState::Opening) => None,
            (NetMode::TcpServer, _) => Some(format!(
                "Listening on {}; {} client(s)",
                self.bound.map_or_else(|| "…".to_owned(), |a| a.to_string()),
                self.peers.len()
            )),
            (NetMode::TcpClient, _) => self.peers.first().map(|p| format!("Connected to {p}")),
            (NetMode::Udp, _) => self.bound.map(|a| format!("Bound to {a}")),
        }
    }

    fn target_ui(&mut self, ui: &mut egui::Ui) {
        let everyone = match self.running {
            Some(NetMode::TcpServer) => "All clients",
            Some(NetMode::Udp) => "Remote address",
            _ => return,
        };
        let name = |t: Option<SocketAddr>| t.map_or_else(|| everyone.to_owned(), |p| p.to_string());
        egui::ComboBox::new("net-target", "Send to")
            .selected_text(name(self.target))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.target, None, everyone);
                for peer in &self.peers {
                    ui.selectable_value(&mut self.target, Some(*peer), peer.to_string());
                }
            });
    }
}

fn address(ui: &mut egui::Ui, label: &str, text: &mut String, hint: &str) {
    let label = ui.label(label);
    ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .desired_width(200.0),
    )
    .labelled_by(label.id);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(mode: NetMode) -> NetForm {
        NetForm {
            mode,
            ..NetForm::default()
        }
    }

    #[test]
    fn the_server_needs_an_ip_and_port() {
        let mut f = form(NetMode::TcpServer);
        assert_eq!(
            f.to_spec(),
            Ok(NetSpec::TcpServer(TcpServerSpec {
                bind: "0.0.0.0:9000".parse().unwrap()
            }))
        );
        f.server_bind = " [::1]:0 ".to_owned();
        assert!(f.to_spec().is_ok());
        for bad in ["", "9000", "localhost:9000", "1.2.3.4:99999"] {
            f.server_bind = bad.to_owned();
            assert_eq!(f.to_spec(), Err(BAD_ADDRESS), "{bad}");
        }
    }

    #[test]
    fn the_client_takes_a_name_or_an_ip() {
        let mut f = form(NetMode::TcpClient);
        for good in ["127.0.0.1:9000", "example.com:80", "[::1]:22"] {
            f.client_remote = good.to_owned();
            assert_eq!(
                f.to_spec(),
                Ok(NetSpec::TcpClient(TcpClientSpec::new(good))),
                "{good}"
            );
        }
        for bad in ["", "example.com", ":80", "host:0", "host:http"] {
            f.client_remote = bad.to_owned();
            assert_eq!(f.to_spec(), Err(BAD_REMOTE), "{bad}");
        }
    }

    #[test]
    fn udp_has_an_optional_remote() {
        let mut f = form(NetMode::Udp);
        assert_eq!(
            f.to_spec(),
            Ok(NetSpec::Udp(UdpSpec {
                bind: "0.0.0.0:9001".parse().unwrap(),
                default_peer: None
            }))
        );
        f.udp_remote = "127.0.0.1:9002".to_owned();
        let Ok(NetSpec::Udp(spec)) = f.to_spec() else {
            panic!("valid")
        };
        assert_eq!(spec.default_peer, Some("127.0.0.1:9002".parse().unwrap()));
        f.udp_remote = "nowhere".to_owned();
        assert_eq!(f.to_spec(), Err(BAD_ADDRESS));
    }

    #[test]
    fn an_invalid_form_does_not_start() {
        let mut tool = NetTool::default();
        tool.form.server_bind = "nope".to_owned();
        assert!(!tool.start(Arc::new(|| {})));
        assert_eq!(tool.state(), ConnectionState::Closed);
    }
}
