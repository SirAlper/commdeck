//! A snapshot of the machine's TCP and UDP sockets, with the owning process where the OS
//! shows it (ADR-0006): `/proc` on Linux, the system's `lsof` on macOS. No `unsafe`, no
//! new dependencies; the parsers are pure functions tested on recorded output.

use std::fmt;
use std::net::SocketAddr;

pub mod lsof;
pub mod procfs;

/// The transport protocol of a socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Protocol {
    /// TCP.
    Tcp,
    /// UDP.
    Udp,
}

impl fmt::Display for Protocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Protocol::Tcp => "TCP",
            Protocol::Udp => "UDP",
        })
    }
}

/// The state of a TCP socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TcpState {
    /// Waiting for connections.
    Listen,
    /// Connected.
    Established,
    /// Connecting.
    SynSent,
    /// A connection request was received.
    SynReceived,
    /// Closing, our FIN sent.
    FinWait1,
    /// Closing, our FIN acknowledged.
    FinWait2,
    /// The peer closed; we have not.
    CloseWait,
    /// Both sides closing at once.
    Closing,
    /// Waiting for the last acknowledgement.
    LastAck,
    /// Closed, waiting for stray packets.
    TimeWait,
    /// Closed.
    Closed,
}

impl TcpState {
    /// The state from its usual name (`LISTEN`, `ESTABLISHED`, `SYN_RCVD`/`SYN_RECV`,
    /// `FIN_WAIT_1`/`FIN_WAIT1`, …).
    pub fn from_name(name: &str) -> Option<TcpState> {
        Some(match name {
            "LISTEN" => TcpState::Listen,
            "ESTABLISHED" => TcpState::Established,
            "SYN_SENT" => TcpState::SynSent,
            "SYN_RCVD" | "SYN_RECV" => TcpState::SynReceived,
            "FIN_WAIT_1" | "FIN_WAIT1" => TcpState::FinWait1,
            "FIN_WAIT_2" | "FIN_WAIT2" => TcpState::FinWait2,
            "CLOSE_WAIT" => TcpState::CloseWait,
            "CLOSING" => TcpState::Closing,
            "LAST_ACK" => TcpState::LastAck,
            "TIME_WAIT" => TcpState::TimeWait,
            "CLOSED" | "CLOSE" => TcpState::Closed,
            _ => return None,
        })
    }

    /// The usual name.
    pub fn name(self) -> &'static str {
        match self {
            TcpState::Listen => "LISTEN",
            TcpState::Established => "ESTABLISHED",
            TcpState::SynSent => "SYN_SENT",
            TcpState::SynReceived => "SYN_RECEIVED",
            TcpState::FinWait1 => "FIN_WAIT_1",
            TcpState::FinWait2 => "FIN_WAIT_2",
            TcpState::CloseWait => "CLOSE_WAIT",
            TcpState::Closing => "CLOSING",
            TcpState::LastAck => "LAST_ACK",
            TcpState::TimeWait => "TIME_WAIT",
            TcpState::Closed => "CLOSED",
        }
    }
}

/// One socket.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Socket {
    /// TCP or UDP.
    pub protocol: Protocol,
    /// The local address; an unspecified address (`0.0.0.0`, `::`) means every interface,
    /// port 0 an unbound socket.
    pub local: SocketAddr,
    /// The peer, for a connected socket.
    pub remote: Option<SocketAddr>,
    /// The TCP state; `None` for UDP.
    pub state: Option<TcpState>,
    /// The owning process, if the OS shows it to this user.
    pub pid: Option<u32>,
    /// The owning process's name, if the OS shows it to this user.
    pub process: Option<String>,
}

impl Socket {
    /// Whether the socket waits for peers: a listening TCP socket, or a UDP socket bound to
    /// a port with no fixed peer.
    pub fn is_listening(&self) -> bool {
        match self.protocol {
            Protocol::Tcp => self.state == Some(TcpState::Listen),
            Protocol::Udp => self.remote.is_none() && self.local.port() != 0,
        }
    }
}

/// Why a snapshot could not be taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NetinfoError {
    /// This OS has no collector yet.
    #[error("listing sockets is not supported on this system")]
    Unsupported,
    /// A system file or tool could not be read or run.
    #[error("{source_name}: {message}")]
    Io {
        /// The file or tool.
        source_name: String,
        /// What went wrong.
        message: String,
    },
}

/// The machine's TCP and UDP sockets now, without duplicates (a socket shared by several
/// descriptors or processes is listed once per process).
///
/// # Errors
///
/// If the system's socket table cannot be read at all. Sockets of processes this user
/// cannot see are still listed, with `pid` and `process` unknown.
pub fn sockets() -> Result<Vec<Socket>, NetinfoError> {
    let mut sockets = collect()?;
    let mut seen = std::collections::HashSet::new();
    sockets.retain(|s| seen.insert(s.clone()));
    Ok(sockets)
}

#[cfg(target_os = "linux")]
fn collect() -> Result<Vec<Socket>, NetinfoError> {
    procfs::sockets()
}

#[cfg(target_os = "macos")]
fn collect() -> Result<Vec<Socket>, NetinfoError> {
    lsof::sockets()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn collect() -> Result<Vec<Socket>, NetinfoError> {
    Err(NetinfoError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn socket(
        protocol: Protocol,
        local: &str,
        remote: Option<&str>,
        state: Option<TcpState>,
    ) -> Socket {
        Socket {
            protocol,
            local: local.parse().unwrap(),
            remote: remote.map(|r| r.parse().unwrap()),
            state,
            pid: None,
            process: None,
        }
    }

    #[test]
    fn listening_means_listen_for_tcp_and_bound_without_peer_for_udp() {
        assert!(socket(Protocol::Tcp, "0.0.0.0:80", None, Some(TcpState::Listen)).is_listening());
        assert!(
            !socket(
                Protocol::Tcp,
                "10.0.0.2:5000",
                Some("10.0.0.1:80"),
                Some(TcpState::Established)
            )
            .is_listening()
        );
        assert!(socket(Protocol::Udp, "[::]:5353", None, None).is_listening());
        assert!(!socket(Protocol::Udp, "0.0.0.0:0", None, None).is_listening());
        assert!(!socket(Protocol::Udp, "10.0.0.2:5000", Some("10.0.0.1:53"), None).is_listening());
    }

    #[test]
    fn state_names_round_trip() {
        for state in [
            TcpState::Listen,
            TcpState::Established,
            TcpState::SynSent,
            TcpState::FinWait1,
            TcpState::FinWait2,
            TcpState::CloseWait,
            TcpState::Closing,
            TcpState::LastAck,
            TcpState::TimeWait,
            TcpState::Closed,
        ] {
            assert_eq!(TcpState::from_name(state.name()), Some(state));
        }
        assert_eq!(TcpState::from_name("SYN_RCVD"), Some(TcpState::SynReceived));
        assert_eq!(TcpState::from_name("SYN_RECV"), Some(TcpState::SynReceived));
        assert_eq!(TcpState::from_name("BOUND"), None);
    }
}
