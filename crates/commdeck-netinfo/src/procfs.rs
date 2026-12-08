//! Linux: `/proc/net/{tcp,tcp6,udp,udp6}`, and `/proc/<pid>/fd` + `/proc/<pid>/comm` for
//! the owners.
//!
//! The kernel prints each address word as the native-endian `u32` it holds in network
//! byte order, so the bytes are recovered with `to_ne_bytes`; ports are printed as numbers.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;

use crate::{NetinfoError, Protocol, Socket, TcpState};

/// A socket row before its owner is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The socket, without `pid` and `process`.
    pub socket: Socket,
    /// The socket's inode, which `/proc/<pid>/fd/*` links to as `socket:[inode]`.
    pub inode: u64,
}

/// Reads the four tables and the owners.
///
/// # Errors
///
/// If no table can be read at all.
pub fn sockets() -> Result<Vec<Socket>, NetinfoError> {
    let tables = [
        ("/proc/net/tcp", Protocol::Tcp),
        ("/proc/net/tcp6", Protocol::Tcp),
        ("/proc/net/udp", Protocol::Udp),
        ("/proc/net/udp6", Protocol::Udp),
    ];
    let mut rows = Vec::new();
    let mut read_any = false;
    let mut last_error = None;
    for (path, protocol) in tables {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                read_any = true;
                rows.extend(parse_table(&text, protocol));
            }
            Err(error) => last_error = Some((path, error)),
        }
    }
    if !read_any {
        let (path, error) = last_error.unwrap_or(("/proc/net", std::io::Error::other("no tables")));
        return Err(NetinfoError::Io {
            source_name: path.to_owned(),
            message: error.to_string(),
        });
    }
    let owners = owners(Path::new("/proc"));
    Ok(rows
        .into_iter()
        .map(|row| {
            let mut socket = row.socket;
            if let Some((pid, name)) = owners.get(&row.inode) {
                socket.pid = Some(*pid);
                socket.process = name.clone();
            }
            socket
        })
        .collect())
}

/// Parses one `/proc/net/{tcp,tcp6,udp,udp6}` table. Malformed rows are skipped.
pub fn parse_table(text: &str, protocol: Protocol) -> Vec<Row> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let local = parse_addr(fields.get(1)?)?;
            let remote = parse_addr(fields.get(2)?)?;
            let code = u8::from_str_radix(fields.get(3)?, 16).ok()?;
            let inode = fields.get(9)?.parse().ok()?;
            let remote = (!(remote.ip().is_unspecified() && remote.port() == 0)).then_some(remote);
            let state = match protocol {
                Protocol::Tcp => Some(tcp_state(code)?),
                Protocol::Udp => None,
            };
            Some(Row {
                socket: Socket {
                    protocol,
                    local,
                    remote,
                    state,
                    pid: None,
                    process: None,
                },
                inode,
            })
        })
        .collect()
}

/// Parses `0100007F:1F90` (IPv4) or a 32-digit IPv6 address with its port.
pub fn parse_addr(text: &str) -> Option<SocketAddr> {
    let (host, port) = text.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let word = |i: usize| -> Option<[u8; 4]> {
        let digits = host.get(i * 8..i * 8 + 8)?;
        Some(u32::from_str_radix(digits, 16).ok()?.to_ne_bytes())
    };
    let ip = match host.len() {
        8 => IpAddr::V4(Ipv4Addr::from(word(0)?)),
        32 => {
            let mut bytes = [0u8; 16];
            for i in 0..4 {
                bytes[i * 4..i * 4 + 4].copy_from_slice(&word(i)?);
            }
            IpAddr::V6(Ipv6Addr::from(bytes))
        }
        _ => return None,
    };
    Some(SocketAddr::new(ip, port))
}

/// The TCP state for the kernel's state number.
pub fn tcp_state(code: u8) -> Option<TcpState> {
    Some(match code {
        1 => TcpState::Established,
        2 => TcpState::SynSent,
        3 => TcpState::SynReceived,
        4 => TcpState::FinWait1,
        5 => TcpState::FinWait2,
        6 => TcpState::TimeWait,
        7 => TcpState::Closed,
        8 => TcpState::CloseWait,
        9 => TcpState::LastAck,
        10 => TcpState::Listen,
        11 => TcpState::Closing,
        _ => return None,
    })
}

/// Maps socket inodes to their process id and name by reading `<proc>/<pid>/fd/*`.
/// Processes that cannot be read are skipped.
pub fn owners(proc_root: &Path) -> HashMap<u64, (u32, Option<String>)> {
    let mut owners = HashMap::new();
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return owners;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        let Ok(fds) = std::fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        let mut name = None;
        for fd in fds.flatten() {
            let Ok(target) = std::fs::read_link(fd.path()) else {
                continue;
            };
            let Some(inode) = socket_inode(&target.to_string_lossy()) else {
                continue;
            };
            let name = name.get_or_insert_with(|| {
                std::fs::read_to_string(entry.path().join("comm"))
                    .ok()
                    .map(|c| c.trim_end().to_owned())
            });
            owners.entry(inode).or_insert((pid, name.clone()));
        }
    }
    owners
}

/// The inode in a `socket:[12345]` link target.
pub fn socket_inode(target: &str) -> Option<u64> {
    target
        .strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Recorded on a little-endian machine (x86_64 / aarch64), as the kernel prints them there.
    const TCP: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 12345 1 0000000000000000 100 0 0 10 0
   1: 1401A8C0:C350 0101A8C0:0050 01 00000000:00000000 02:00000A2F 00000000  1000        0 12346 2 0000000000000000 20 4 30 10 -1
   2: garbage
";
    const TCP6: &str = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000000000000000000001000000:1F91 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 22222 1 0000000000000000 100 0 0 10 0
   1: 000080FE00000000FF4E4E02F9775E2B:0016 00000000000000000000000001000000:C350 08 00000000:00000000 00:00000000 00000000     0        0 22223 1 0000000000000000 20 4 30 10 -1
";
    const UDP: &str = "   sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops
  100: 00000000:14E9 00000000:0000 07 00000000:00000000 00:00000000 00000000   101        0 33333 2 0000000000000000 0
  101: 1401A8C0:1388 0101A8C0:0035 01 00000000:00000000 00:00000000 00000000  1000        0 33334 2 0000000000000000 0
";

    fn addr(s: &str) -> SocketAddr {
        s.parse().unwrap()
    }

    #[test]
    fn parses_ipv4_tcp() {
        let rows = parse_table(TCP, Protocol::Tcp);
        assert_eq!(rows.len(), 2, "the garbage row is skipped");
        assert_eq!(rows[0].socket.local, addr("127.0.0.1:8080"));
        assert_eq!(rows[0].socket.remote, None);
        assert_eq!(rows[0].socket.state, Some(TcpState::Listen));
        assert_eq!(rows[0].inode, 12345);
        assert_eq!(rows[1].socket.local, addr("192.168.1.20:50000"));
        assert_eq!(rows[1].socket.remote, Some(addr("192.168.1.1:80")));
        assert_eq!(rows[1].socket.state, Some(TcpState::Established));
        assert_eq!(
            (rows[1].socket.pid, rows[1].socket.process.as_ref()),
            (None, None)
        );
    }

    #[test]
    fn parses_ipv6_tcp() {
        let rows = parse_table(TCP6, Protocol::Tcp);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].socket.local, addr("[::1]:8081"));
        assert_eq!(rows[1].socket.local, addr("[fe80::24e:4eff:2b5e:77f9]:22"));
        assert_eq!(rows[1].socket.remote, Some(addr("[::1]:50000")));
        assert_eq!(rows[1].socket.state, Some(TcpState::CloseWait));
    }

    #[test]
    fn udp_has_no_state_and_a_peer_only_when_connected() {
        let rows = parse_table(UDP, Protocol::Udp);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].socket.local, addr("0.0.0.0:5353"));
        assert_eq!((rows[0].socket.remote, rows[0].socket.state), (None, None));
        assert_eq!(rows[1].socket.remote, Some(addr("192.168.1.1:53")));
        assert_eq!(rows[1].socket.state, None);
    }

    #[test]
    fn every_kernel_state() {
        let expected = [
            (1, TcpState::Established),
            (2, TcpState::SynSent),
            (3, TcpState::SynReceived),
            (4, TcpState::FinWait1),
            (5, TcpState::FinWait2),
            (6, TcpState::TimeWait),
            (7, TcpState::Closed),
            (8, TcpState::CloseWait),
            (9, TcpState::LastAck),
            (10, TcpState::Listen),
            (11, TcpState::Closing),
        ];
        for (code, state) in expected {
            assert_eq!(tcp_state(code), Some(state), "{code}");
        }
        assert_eq!(tcp_state(0), None);
        assert_eq!(tcp_state(12), None);
    }

    #[test]
    fn bad_addresses() {
        assert_eq!(parse_addr("0100007F"), None);
        assert_eq!(parse_addr("0100007:1F90"), None);
        assert_eq!(parse_addr("0100007G:1F90"), None);
        assert_eq!(parse_addr("0100007F:1F9G"), None);
    }

    #[test]
    fn socket_link_targets() {
        assert_eq!(socket_inode("socket:[12345]"), Some(12345));
        assert_eq!(socket_inode("pipe:[12345]"), None);
        assert_eq!(socket_inode("/dev/null"), None);
    }
}
