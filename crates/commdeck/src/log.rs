//! The terminal's log: a ring buffer of sent and received chunks, and its export as text.

use std::collections::VecDeque;
use std::io::{self, Write};
use std::net::SocketAddr;

use bytes::Bytes;

/// Whether a chunk was received or sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// From the device.
    Rx,
    /// To the device.
    Tx,
}

/// One chunk of traffic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// When it happened.
    pub wall: jiff::Timestamp,
    /// Which way it went.
    pub direction: Direction,
    /// The bytes.
    pub data: Bytes,
    /// For network endpoints: who sent it or who it went to.
    pub peer: Option<SocketAddr>,
}

/// How entries are written as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rendering {
    /// UTF-8, with control characters and invalid bytes escaped ([`visible_text`]).
    Text,
    /// Hex pairs.
    Hex,
}

/// The newest entries, at most `capacity` of them.
#[derive(Debug, Clone)]
pub struct TerminalLog {
    entries: VecDeque<Entry>,
    capacity: usize,
    dropped: u64,
}

impl TerminalLog {
    /// The default capacity (architecture §2).
    pub const DEFAULT_CAPACITY: usize = 100_000;

    /// An empty log keeping at most `capacity` entries (at least 1).
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            entries: VecDeque::with_capacity(capacity.min(1024)),
            capacity,
            dropped: 0,
        }
    }

    /// Adds an entry, dropping the oldest if the log is full.
    pub fn push(&mut self, entry: Entry) {
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
            self.dropped += 1;
        }
        self.entries.push_back(entry);
    }

    /// The entries, oldest first.
    pub fn entries(&self) -> &VecDeque<Entry> {
        &self.entries
    }

    /// How many entries were dropped because the log was full.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Removes every entry.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.dropped = 0;
    }

    /// Writes one line per entry: ISO 8601 time with the local offset, `RX`/`TX`, the data.
    ///
    /// # Errors
    ///
    /// If writing fails.
    pub fn write_to(
        &self,
        out: &mut impl Write,
        rendering: Rendering,
        zone: &jiff::tz::TimeZone,
    ) -> io::Result<()> {
        for entry in &self.entries {
            let time = entry
                .wall
                .to_zoned_datetime(zone.clone())
                .strftime("%Y-%m-%dT%H:%M:%S%.3f%:z");
            let direction = match entry.direction {
                Direction::Rx => "RX",
                Direction::Tx => "TX",
            };
            let data = match rendering {
                Rendering::Text => visible_text(&entry.data),
                Rendering::Hex => crate::hex::format(&entry.data),
            };
            match entry.peer {
                Some(peer) => writeln!(out, "{time} {direction} {peer} {data}")?,
                None => writeln!(out, "{time} {direction} {data}")?,
            }
        }
        Ok(())
    }
}

/// The bytes as one line of text: valid UTF-8 as is, control characters and invalid
/// bytes as escapes (`\r`, `\n`, `\t`, `\0`, `\xNN`), and `\` as `\\`. Escapes are plain
/// ASCII, so every font can draw them (egui's default fonts lack the U+2400 symbols).
pub fn visible_text(data: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(data.len());
    for chunk in data.utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '\r' => out.push_str("\\r"),
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '\0' => out.push_str("\\0"),
                '\\' => out.push_str("\\\\"),
                c if c.is_control() => {
                    let _ = write!(out, "\\x{:02X}", c as u32);
                }
                c => out.push(c),
            }
        }
        for b in chunk.invalid() {
            let _ = write!(out, "\\x{b:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(direction: Direction, data: &[u8]) -> Entry {
        Entry {
            wall: jiff::Timestamp::UNIX_EPOCH,
            direction,
            data: Bytes::copy_from_slice(data),
            peer: None,
        }
    }

    #[test]
    fn keeps_the_newest_entries_in_order() {
        let mut log = TerminalLog::new(3);
        for i in 0u8..5 {
            log.push(entry(Direction::Rx, &[i]));
        }
        let kept: Vec<u8> = log.entries().iter().map(|e| e.data[0]).collect();
        assert_eq!(kept, vec![2, 3, 4]);
        assert_eq!(log.dropped(), 2);
        log.clear();
        assert!(log.entries().is_empty());
        assert_eq!(log.dropped(), 0);
    }

    #[test]
    fn control_characters_become_visible() {
        assert_eq!(visible_text(b"ok\r\n"), r"ok\r\n");
        assert_eq!(visible_text(b"a\tb\x00\x7f\x1b"), r"a\tb\0\x7F\x1B");
        assert_eq!(visible_text("ünï".as_bytes()), "ünï");
        assert_eq!(visible_text(&[0xff, b'x', 0xc3]), r"\xFFx\xC3");
        assert_eq!(visible_text(br"C:\dir"), r"C:\\dir");
    }

    #[test]
    fn writes_one_line_per_entry_and_reads_back() {
        let mut log = TerminalLog::new(10);
        log.push(entry(Direction::Tx, b"AT\r\n"));
        log.push(entry(Direction::Rx, b"OK\r\n"));
        let mut text = Vec::new();
        log.write_to(&mut text, Rendering::Text, &jiff::tz::TimeZone::UTC)
            .unwrap();
        let text = String::from_utf8(text).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            vec![
                "1970-01-01T00:00:00.000+00:00 TX AT\\r\\n",
                "1970-01-01T00:00:00.000+00:00 RX OK\\r\\n",
            ]
        );

        let mut hex = Vec::new();
        log.write_to(
            &mut hex,
            Rendering::Hex,
            &jiff::tz::TimeZone::fixed(jiff::tz::offset(3)),
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(hex).unwrap().lines().next(),
            Some("1970-01-01T03:00:00.000+03:00 TX 41 54 0D 0A")
        );
    }
}
