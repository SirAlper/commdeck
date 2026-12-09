//! The connections panel: the machine's sockets and serial ports in one view.

use std::net::SocketAddr;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use commdeck_core::Waker;
use commdeck_netinfo::{Protocol, Socket};
use commdeck_serial::PortDescription;
use crossbeam_channel::Receiver;

/// What the table shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    /// Show TCP sockets.
    pub tcp: bool,
    /// Show UDP sockets.
    pub udp: bool,
    /// Only sockets that wait for peers ([`Socket::is_listening`]).
    pub listening_only: bool,
    /// Text that must appear in the address, port, state, process or PID (any case).
    pub query: String,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            tcp: true,
            udp: true,
            listening_only: false,
            query: String::new(),
        }
    }
}

impl Filter {
    /// Whether `socket` is shown.
    pub fn matches(&self, socket: &Socket) -> bool {
        let protocol = match socket.protocol {
            Protocol::Tcp => self.tcp,
            Protocol::Udp => self.udp,
        };
        if !protocol || (self.listening_only && !socket.is_listening()) {
            return false;
        }
        let query = self.query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let mut haystack = vec![
            socket.protocol.to_string(),
            socket.local.to_string(),
            addr_text(socket.local),
            socket.local.port().to_string(),
        ];
        if let Some(remote) = socket.remote {
            haystack.push(remote.to_string());
            haystack.push(addr_text(remote));
        }
        if let Some(state) = socket.state {
            haystack.push(state.name().to_owned());
        }
        if let Some(pid) = socket.pid {
            haystack.push(pid.to_string());
        }
        if let Some(process) = &socket.process {
            haystack.push(process.clone());
        }
        haystack
            .iter()
            .any(|text| text.to_lowercase().contains(&query))
    }
}

/// Sorts sockets by protocol, local port, local address, then peer.
pub fn sort(sockets: &mut [Socket]) {
    sockets.sort_by(|a, b| {
        (a.protocol, a.local.port(), a.local.ip(), a.remote, a.pid).cmp(&(
            b.protocol,
            b.local.port(),
            b.local.ip(),
            b.remote,
            b.pid,
        ))
    });
}

/// An address as the table shows it: `*` for every interface and for an unbound port.
pub fn addr_text(addr: SocketAddr) -> String {
    let host = if addr.ip().is_unspecified() {
        "*".to_owned()
    } else if addr.is_ipv6() {
        format!("[{}]", addr.ip())
    } else {
        addr.ip().to_string()
    };
    let port = if addr.port() == 0 {
        "*".to_owned()
    } else {
        addr.port().to_string()
    };
    format!("{host}:{port}")
}

/// The automatic refresh intervals offered, in seconds.
pub const REFRESH_INTERVALS: [u64; 4] = [1, 2, 5, 10];

/// One snapshot of sockets and serial ports.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// The sockets, or why they could not be listed.
    pub sockets: Result<Vec<Socket>, String>,
    /// The serial ports, or why they could not be listed.
    pub ports: Result<Vec<PortDescription>, String>,
    /// When it was taken.
    pub taken_at: Option<jiff::Timestamp>,
}

impl Snapshot {
    /// Takes a snapshot now, on the calling thread.
    pub fn take() -> Snapshot {
        let mut sockets = commdeck_netinfo::sockets().map_err(|e| e.to_string());
        if let Ok(sockets) = &mut sockets {
            sort(sockets);
        }
        let ports = commdeck_serial::list_ports().map_err(|e| e.to_string());
        Snapshot {
            sockets,
            ports,
            taken_at: Some(jiff::Timestamp::now()),
        }
    }
}

struct Pending {
    result: Receiver<Snapshot>,
    thread: JoinHandle<()>,
}

/// The connections panel.
#[derive(Default)]
pub struct ConnectionsView {
    /// What the table shows.
    pub filter: Filter,
    /// Refresh every this many seconds, or only on demand.
    pub auto_refresh: Option<u64>,
    snapshot: Option<Snapshot>,
    pending: Option<Pending>,
    requested_at: Option<Instant>,
}

impl std::fmt::Debug for ConnectionsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionsView")
            .field("filter", &self.filter)
            .field("auto_refresh", &self.auto_refresh)
            .field("refreshing", &self.pending.is_some())
            .finish_non_exhaustive()
    }
}

impl Drop for ConnectionsView {
    fn drop(&mut self) {
        if let Some(pending) = self.pending.take() {
            let _ = pending.thread.join();
        }
    }
}

impl ConnectionsView {
    /// The last snapshot, if one was taken.
    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_ref()
    }

    /// Replaces the snapshot (tests, or a snapshot taken elsewhere).
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = Some(snapshot);
    }

    /// Whether a snapshot is being taken.
    pub fn is_refreshing(&self) -> bool {
        self.pending.is_some()
    }

    /// Takes a new snapshot on a worker thread; `waker` runs when it is ready. Does
    /// nothing if one is already being taken.
    pub fn refresh(&mut self, waker: Waker) {
        if self.pending.is_some() {
            return;
        }
        let (tx, result) = crossbeam_channel::bounded(1);
        let spawned = std::thread::Builder::new()
            .name("connections-snapshot".to_owned())
            .spawn(move || {
                let _ = tx.send(Snapshot::take());
                waker();
            });
        match spawned {
            Ok(thread) => {
                self.pending = Some(Pending { result, thread });
                self.requested_at = Some(Instant::now());
            }
            Err(error) => {
                tracing::warn!(%error, "could not start the connections snapshot thread");
            }
        }
    }

    /// Takes a finished snapshot, if there is one.
    pub fn poll(&mut self) {
        let Some(pending) = &self.pending else { return };
        let Ok(snapshot) = pending.result.try_recv() else {
            return;
        };
        if let Some(pending) = self.pending.take() {
            let _ = pending.thread.join();
        }
        self.snapshot = Some(snapshot);
    }

    /// The sockets the filter shows, in table order.
    pub fn visible(&self) -> Vec<&Socket> {
        match self.snapshot.as_ref().map(|s| &s.sockets) {
            Some(Ok(sockets)) => sockets.iter().filter(|s| self.filter.matches(s)).collect(),
            _ => Vec::new(),
        }
    }

    /// Draws the panel. Returns the path of a serial port whose "Open in terminal" button
    /// was clicked; the button is enabled only if `terminal_free`.
    pub fn ui(&mut self, ui: &mut egui::Ui, terminal_free: bool) -> Option<String> {
        self.poll();
        let waker = {
            let ctx = ui.ctx().clone();
            move || -> Waker {
                let ctx = ctx.clone();
                std::sync::Arc::new(move || ctx.request_repaint())
            }
        };
        if self.snapshot.is_none() && self.pending.is_none() {
            self.refresh(waker());
        }
        if let (Some(seconds), Some(at)) = (self.auto_refresh, self.requested_at) {
            let interval = Duration::from_secs(seconds);
            let elapsed = at.elapsed();
            if elapsed >= interval {
                self.refresh(waker());
            } else {
                ui.ctx().request_repaint_after(interval - elapsed);
            }
        }

        let mut open = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.pending.is_none(), egui::Button::new("Refresh"))
                .clicked()
            {
                self.refresh(waker());
            }
            let label = |s: Option<u64>| s.map_or("Manual".to_owned(), |s| format!("Every {s} s"));
            egui::ComboBox::new("connections-auto-refresh", "Auto refresh")
                .selected_text(label(self.auto_refresh))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.auto_refresh, None, label(None));
                    for s in REFRESH_INTERVALS {
                        ui.selectable_value(&mut self.auto_refresh, Some(s), label(Some(s)));
                    }
                });
            ui.separator();
            ui.checkbox(&mut self.filter.tcp, "TCP");
            ui.checkbox(&mut self.filter.udp, "UDP");
            ui.checkbox(&mut self.filter.listening_only, "Listening only");
            let search = ui.label("Search");
            ui.add(
                egui::TextEdit::singleline(&mut self.filter.query)
                    .hint_text("port, address, process")
                    .desired_width(180.0),
            )
            .labelled_by(search.id);
        });
        ui.separator();

        let Some(snapshot) = &self.snapshot else {
            ui.label("Listing sockets…");
            return None;
        };

        egui::CollapsingHeader::new(match &snapshot.ports {
            Ok(ports) => format!("Serial ports ({})", ports.len()),
            Err(_) => "Serial ports".to_owned(),
        })
        .default_open(true)
        .show(ui, |ui| match &snapshot.ports {
            Err(error) => {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("Listing serial ports failed: {error}"),
                );
            }
            Ok(ports) if ports.is_empty() => {
                ui.label("No serial ports found.");
            }
            Ok(ports) => {
                egui::Grid::new("serial-ports-table")
                    .striped(true)
                    .num_columns(4)
                    .show(ui, |ui| {
                        for port in ports {
                            ui.monospace(&port.path);
                            ui.label(&port.description);
                            ui.label(egui::RichText::new(&port.hardware_id).weak());
                            if ui
                                .add_enabled(
                                    terminal_free,
                                    egui::Button::new(format!("Open {} in terminal", port.path)),
                                )
                                .clicked()
                            {
                                open = Some(port.path.clone());
                            }
                            ui.end_row();
                        }
                    });
            }
        });

        let visible = self.visible();
        let header = match &snapshot.sockets {
            Ok(all) => format!("Sockets ({} of {})", visible.len(), all.len()),
            Err(_) => "Sockets".to_owned(),
        };
        egui::CollapsingHeader::new(header)
            .default_open(true)
            .show(ui, |ui| {
                if let Err(error) = &snapshot.sockets {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        format!("Listing sockets failed: {error}"),
                    );
                    return;
                }
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        egui::Grid::new("sockets-table")
                            .striped(true)
                            .num_columns(6)
                            .show(ui, |ui| {
                                for title in
                                    ["Protocol", "Local", "Remote", "State", "PID", "Process"]
                                {
                                    ui.strong(title);
                                }
                                ui.end_row();
                                let unknown = |ui: &mut egui::Ui| {
                                    ui.label(egui::RichText::new("unknown").weak());
                                };
                                for socket in visible {
                                    ui.label(socket.protocol.to_string());
                                    ui.monospace(addr_text(socket.local));
                                    ui.monospace(socket.remote.map_or_else(String::new, addr_text));
                                    ui.label(socket.state.map_or("", |s| s.name()));
                                    match socket.pid {
                                        Some(pid) => {
                                            ui.monospace(pid.to_string());
                                        }
                                        None => unknown(ui),
                                    }
                                    match &socket.process {
                                        Some(process) => {
                                            ui.label(process);
                                        }
                                        None => unknown(ui),
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            });
        open
    }
}

#[cfg(test)]
mod tests {
    use commdeck_netinfo::TcpState;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn socket(
        protocol: Protocol,
        local: &str,
        remote: Option<&str>,
        state: Option<TcpState>,
        owner: Option<(u32, &str)>,
    ) -> Socket {
        Socket {
            protocol,
            local: local.parse().unwrap(),
            remote: remote.map(|r| r.parse().unwrap()),
            state,
            pid: owner.map(|(pid, _)| pid),
            process: owner.map(|(_, name)| name.to_owned()),
        }
    }

    fn sample() -> Vec<Socket> {
        vec![
            socket(
                Protocol::Udp,
                "0.0.0.0:5353",
                None,
                None,
                Some((300, "mDNSResponder")),
            ),
            socket(
                Protocol::Tcp,
                "127.0.0.1:8080",
                None,
                Some(TcpState::Listen),
                Some((100, "server")),
            ),
            socket(
                Protocol::Tcp,
                "10.0.0.2:50000",
                Some("10.0.0.1:443"),
                Some(TcpState::Established),
                None,
            ),
            socket(
                Protocol::Tcp,
                "[::]:22",
                None,
                Some(TcpState::Listen),
                Some((1, "sshd")),
            ),
        ]
    }

    #[test]
    fn the_default_filter_shows_everything() {
        let filter = Filter::default();
        assert!(sample().iter().all(|s| filter.matches(s)));
    }

    #[test]
    fn protocol_and_listening_filters() {
        let sockets = sample();
        let count = |f: &Filter| sockets.iter().filter(|s| f.matches(s)).count();
        assert_eq!(
            count(&Filter {
                udp: false,
                ..Filter::default()
            }),
            3
        );
        assert_eq!(
            count(&Filter {
                tcp: false,
                ..Filter::default()
            }),
            1
        );
        assert_eq!(
            count(&Filter {
                listening_only: true,
                ..Filter::default()
            }),
            3
        );
        assert_eq!(
            count(&Filter {
                listening_only: true,
                udp: false,
                ..Filter::default()
            }),
            2
        );
        assert_eq!(
            count(&Filter {
                tcp: false,
                udp: false,
                ..Filter::default()
            }),
            0
        );
    }

    #[test]
    fn search_looks_at_ports_addresses_states_processes_and_pids() {
        let sockets = sample();
        let found = |q: &str| -> Vec<u16> {
            let f = Filter {
                query: q.to_owned(),
                ..Filter::default()
            };
            sockets
                .iter()
                .filter(|s| f.matches(s))
                .map(|s| s.local.port())
                .collect()
        };
        assert_eq!(found("8080"), [8080]);
        assert_eq!(found("SSHD"), [22]);
        assert_eq!(found("10.0.0.1"), [50000]);
        assert_eq!(found("establ"), [50000]);
        assert_eq!(found("udp"), [5353]);
        assert_eq!(found(" 300 "), [5353]);
        assert_eq!(found("*:22"), [22]);
        assert!(found("nothing-like-this").is_empty());
    }

    #[test]
    fn sorts_by_protocol_then_port() {
        let mut sockets = sample();
        sort(&mut sockets);
        let order: Vec<(Protocol, u16)> = sockets
            .iter()
            .map(|s| (s.protocol, s.local.port()))
            .collect();
        assert_eq!(
            order,
            [
                (Protocol::Tcp, 22),
                (Protocol::Tcp, 8080),
                (Protocol::Tcp, 50000),
                (Protocol::Udp, 5353)
            ]
        );
    }

    #[test]
    fn addresses_show_stars_for_any() {
        assert_eq!(addr_text("0.0.0.0:80".parse().unwrap()), "*:80");
        assert_eq!(addr_text("[::]:0".parse().unwrap()), "*:*");
        assert_eq!(addr_text("[::1]:80".parse().unwrap()), "[::1]:80");
        assert_eq!(addr_text("127.0.0.1:0".parse().unwrap()), "127.0.0.1:*");
    }

    fn view() -> ConnectionsView {
        let mut view = ConnectionsView::default();
        let port = PortDescription {
            path: "/dev/ttyUSB0".to_owned(),
            description: "USB serial".to_owned(),
            hardware_id: "USB VID:PID=0403:6001".to_owned(),
        };
        view.set_snapshot(Snapshot {
            sockets: Ok(sample()),
            ports: Ok(vec![port]),
            taken_at: None,
        });
        view
    }

    #[test]
    fn the_table_shows_rows_and_unknown_owners() {
        let mut view = view();
        let harness = Harness::new_ui(|ui| {
            view.ui(ui, true);
        });
        harness.get_by_label("Sockets (4 of 4)");
        harness.get_by_label("127.0.0.1:8080");
        harness.get_by_label("sshd");
        assert_eq!(
            harness.get_all_by_label("unknown").count(),
            2,
            "the PID and the process"
        );
        harness.get_by_label("/dev/ttyUSB0");
    }

    #[test]
    fn the_filter_hides_rows() {
        let mut view = view();
        view.filter.query = "ssh".to_owned();
        let harness = Harness::new_ui(|ui| {
            view.ui(ui, true);
        });
        harness.get_by_label("Sockets (1 of 4)");
        assert!(harness.query_by_label("127.0.0.1:8080").is_none());
    }

    #[test]
    fn open_in_terminal_returns_the_path() {
        let mut view = view();
        let mut opened = None;
        let mut harness = Harness::new_ui(|ui| {
            if let Some(path) = view.ui(ui, true) {
                opened = Some(path);
            }
        });
        harness
            .get_by_label("Open /dev/ttyUSB0 in terminal")
            .click();
        harness.run();
        drop(harness);
        assert_eq!(opened.as_deref(), Some("/dev/ttyUSB0"));
    }
}
