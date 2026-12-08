//! macOS (and any system with `lsof`): the field output of `lsof -nP +c 0 -i -F pctPnT -T s`.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use crate::{NetinfoError, Protocol, Socket, TcpState};

/// The arguments `lsof` is run with: numeric hosts and ports, full command names, internet sockets only, field
/// output (process id, command, descriptor, type, protocol, name, TCP state).
pub const ARGS: &[&str] = &["-nP", "+c", "0", "-i", "-F", "pctPnT", "-T", "s"];

/// Runs the system's `lsof` and parses its output.
///
/// # Errors
///
/// If `lsof` cannot be run.
pub fn sockets() -> Result<Vec<Socket>, NetinfoError> {
    let output = std::process::Command::new("lsof")
        .args(ARGS)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| NetinfoError::Io {
            source_name: "lsof".to_owned(),
            message: error.to_string(),
        })?;
    // lsof exits with 1 when nothing matched or some processes could not be read; the
    // output is still what it found.
    Ok(parse(&String::from_utf8_lossy(&output.stdout)))
}

/// Parses `lsof` field output (one field per line, the first character naming it).
/// Lines it does not know are ignored; a file without a protocol or a name is skipped.
pub fn parse(output: &str) -> Vec<Socket> {
    #[derive(Default)]
    struct File {
        ipv6: bool,
        protocol: Option<Protocol>,
        name: Option<String>,
        state: Option<TcpState>,
    }

    fn finish(
        file: Option<File>,
        pid: Option<u32>,
        process: &Option<String>,
        out: &mut Vec<Socket>,
    ) {
        let Some(file) = file else { return };
        let (Some(protocol), Some(name)) = (file.protocol, file.name) else {
            return;
        };
        let (local, remote) = match name.split_once("->") {
            Some((local, remote)) => (local, Some(remote)),
            None => (name.as_str(), None),
        };
        let Some(local) = parse_addr(local, file.ipv6) else {
            return;
        };
        let remote = match remote {
            Some(remote) => match parse_addr(remote, file.ipv6) {
                Some(remote) => Some(remote),
                None => return,
            },
            None => None,
        };
        let state = match protocol {
            Protocol::Tcp => file.state,
            Protocol::Udp => None,
        };
        out.push(Socket {
            protocol,
            local,
            remote,
            state,
            pid,
            process: process.clone(),
        });
    }

    let mut out = Vec::new();
    let mut pid = None;
    let mut process = None;
    let mut file: Option<File> = None;
    for line in output.lines() {
        let mut chars = line.chars();
        let Some(field) = chars.next() else { continue };
        let value = chars.as_str();
        match field {
            'p' => {
                finish(file.take(), pid, &process, &mut out);
                pid = value.parse().ok();
                process = None;
            }
            'c' => process = Some(value.to_owned()),
            'f' => {
                finish(file.take(), pid, &process, &mut out);
                file = Some(File::default());
            }
            't' | 'P' | 'n' | 'T' => {
                let file = file.get_or_insert_with(File::default);
                match field {
                    't' => file.ipv6 = value == "IPv6",
                    'P' => {
                        file.protocol = match value {
                            "TCP" => Some(Protocol::Tcp),
                            "UDP" => Some(Protocol::Udp),
                            _ => None,
                        }
                    }
                    'n' => file.name = Some(value.to_owned()),
                    _ => {
                        if let Some(state) = value.strip_prefix("ST=") {
                            file.state = TcpState::from_name(state);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    finish(file, pid, &process, &mut out);
    out
}

/// Parses an `lsof` address: `127.0.0.1:80`, `*:5353`, `[::1]:8080`, `[fe80::1%lo0]:123`,
/// `*:*`. `*` as host is the unspecified address of the family; `*` as port is 0.
pub fn parse_addr(text: &str, ipv6: bool) -> Option<SocketAddr> {
    let (host, port) = text.rsplit_once(':')?;
    let port = if port == "*" { 0 } else { port.parse().ok()? };
    let ip = if host == "*" {
        if ipv6 {
            IpAddr::V6(Ipv6Addr::UNSPECIFIED)
        } else {
            IpAddr::V4(Ipv4Addr::UNSPECIFIED)
        }
    } else if let Some(inner) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        let without_scope = inner.split_once('%').map_or(inner, |(addr, _)| addr);
        IpAddr::V6(without_scope.parse().ok()?)
    } else {
        IpAddr::V4(host.parse().ok()?)
    };
    Some(SocketAddr::new(ip, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = "\
p620
cControlCenter
f10
tIPv4
PTCP
n*:7000
TST=LISTEN
f11
tIPv6
PTCP
n*:7000
TST=LISTEN
p623
cidentityservicesd
f7
tIPv4
PUDP
n*:*
f9
tIPv6
PUDP
n*:5353
p683
cGlobalProtect
f3
tIPv4
PTCP
n127.0.0.1:49196->127.0.0.1:4767
TST=ESTABLISHED
TQR=0
f4
tIPv6
PTCP
n[fe80::1%lo0]:22->[::1]:50000
TST=CLOSE_WAIT
f5
tIPv4
PUDP
n192.168.1.20:5000->192.168.1.1:53
";

    fn addr(s: &str) -> SocketAddr {
        s.parse().unwrap()
    }

    #[test]
    fn parses_every_socket_with_its_process() {
        let sockets = parse(FIXTURE);
        assert_eq!(sockets.len(), 7);

        let s = &sockets[0];
        assert_eq!(
            (s.protocol, s.local, s.remote, s.state),
            (
                Protocol::Tcp,
                addr("0.0.0.0:7000"),
                None,
                Some(TcpState::Listen)
            )
        );
        assert_eq!(
            (s.pid, s.process.as_deref()),
            (Some(620), Some("ControlCenter"))
        );
        assert_eq!(sockets[1].local, addr("[::]:7000"));

        let s = &sockets[2];
        assert_eq!(
            (s.protocol, s.local, s.remote, s.state),
            (Protocol::Udp, addr("0.0.0.0:0"), None, None)
        );
        assert_eq!(s.process.as_deref(), Some("identityservicesd"));
        assert_eq!(sockets[3].local, addr("[::]:5353"));

        let s = &sockets[4];
        assert_eq!(s.local, addr("127.0.0.1:49196"));
        assert_eq!(s.remote, Some(addr("127.0.0.1:4767")));
        assert_eq!(s.state, Some(TcpState::Established));
        assert_eq!(
            (s.pid, s.process.as_deref()),
            (Some(683), Some("GlobalProtect"))
        );

        let s = &sockets[5];
        assert_eq!(s.local, addr("[fe80::1]:22"));
        assert_eq!(s.remote, Some(addr("[::1]:50000")));
        assert_eq!(s.state, Some(TcpState::CloseWait));

        let s = &sockets[6];
        assert_eq!(
            (s.protocol, s.remote, s.state),
            (Protocol::Udp, Some(addr("192.168.1.1:53")), None)
        );
    }

    #[test]
    fn addresses() {
        assert_eq!(
            parse_addr("127.0.0.1:80", false),
            Some(addr("127.0.0.1:80"))
        );
        assert_eq!(parse_addr("*:5353", false), Some(addr("0.0.0.0:5353")));
        assert_eq!(parse_addr("*:5353", true), Some(addr("[::]:5353")));
        assert_eq!(parse_addr("*:*", true), Some(addr("[::]:0")));
        assert_eq!(parse_addr("[::1]:8080", true), Some(addr("[::1]:8080")));
        assert_eq!(
            parse_addr("[fe80::1%en0]:123", true),
            Some(addr("[fe80::1]:123"))
        );
        assert_eq!(parse_addr("localhost:80", false), None);
        assert_eq!(parse_addr("127.0.0.1", false), None);
    }

    #[test]
    fn garbage_is_ignored() {
        assert!(parse("").is_empty());
        assert!(parse("x\np12\nf3\nPTCP\n").is_empty(), "no name");
        assert!(
            parse("pnot-a-pid\nf3\ntIPv4\nPSCTP\nn*:9\n").is_empty(),
            "unknown protocol"
        );
        let s = parse("f3\ntIPv4\nPTCP\nn*:9\nTST=LISTEN\n");
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].pid, s[0].process.as_deref()), (None, None));
    }
}
