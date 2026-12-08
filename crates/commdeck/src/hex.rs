//! Hex input and output for the terminal.

use std::fmt;

/// Why a hex string could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HexError {
    /// A character that is not a hex digit, a separator or a `0x` prefix, at this character index.
    InvalidDigit {
        /// The character.
        found: char,
        /// Its index in the input, counted in characters.
        at: usize,
    },
    /// A group with an odd number of digits, starting at this character index.
    OddLength {
        /// Where the group starts.
        at: usize,
    },
}

impl fmt::Display for HexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HexError::InvalidDigit { found, at } => {
                write!(f, "'{found}' at position {} is not a hex digit", at + 1)
            }
            HexError::OddLength { at } => write!(
                f,
                "the group at position {} has an odd number of digits",
                at + 1
            ),
        }
    }
}

/// Parses hex bytes: groups of digit pairs separated by whitespace, `,` or `:`, each group with an
/// optional `0x`/`0X` prefix, e.g. `48 65 6c 0x6c 6F` or `48656c6c6f`.
pub fn parse(input: &str) -> Result<Vec<u8>, HexError> {
    let chars: Vec<char> = input.chars().collect();
    let is_separator = |c: char| c.is_whitespace() || c == ',' || c == ':';
    let mut bytes = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if is_separator(chars[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && !is_separator(chars[i]) {
            i += 1;
        }
        let group = &chars[start..i];
        let (digits, offset) = match group {
            ['0', 'x' | 'X'] => {
                return Err(HexError::InvalidDigit {
                    found: group[1],
                    at: start + 1,
                });
            }
            ['0', 'x' | 'X', rest @ ..] => (rest, start + 2),
            _ => (group, start),
        };
        let mut values = Vec::with_capacity(digits.len());
        for (k, &c) in digits.iter().enumerate() {
            match c.to_digit(16) {
                Some(v) => values.push(v as u8),
                None => {
                    return Err(HexError::InvalidDigit {
                        found: c,
                        at: offset + k,
                    });
                }
            }
        }
        if values.len() % 2 != 0 {
            return Err(HexError::OddLength { at: start });
        }
        bytes.extend(values.chunks(2).map(|pair| pair[0] << 4 | pair[1]));
    }
    Ok(bytes)
}

/// Formats bytes as uppercase hex pairs separated by spaces, e.g. `48 65 6C`.
pub fn format(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&std::format!("{b:02X}"));
    }
    out
}

/// Bytes per row of a hex dump.
pub const DUMP_WIDTH: usize = 16;

/// One row of a hex dump: the offset, up to [`DUMP_WIDTH`] bytes as hex (padded so the
/// columns line up) and the bytes as ASCII, with `.` for anything not printable.
pub fn dump_line(offset: usize, chunk: &[u8]) -> String {
    let mut hex = format(&chunk[..chunk.len().min(DUMP_WIDTH)]);
    let width = DUMP_WIDTH * 3 - 1;
    while hex.len() < width {
        hex.push(' ');
    }
    let ascii: String = chunk
        .iter()
        .take(DUMP_WIDTH)
        .map(|&b| {
            if (0x20..0x7f).contains(&b) {
                b as char
            } else {
                '.'
            }
        })
        .collect();
    std::format!("{offset:04X}  {hex}  |{ascii}|")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pairs_with_separators_and_prefixes() {
        assert_eq!(parse("48 65 6c 0x6c 6F").unwrap(), b"Hello");
        assert_eq!(parse("48656c6c6f").unwrap(), b"Hello");
        assert_eq!(
            parse(" 0A,0d:FF\n00\t").unwrap(),
            vec![0x0a, 0x0d, 0xff, 0x00]
        );
        assert_eq!(parse("0X0102").unwrap(), vec![1, 2]);
    }

    #[test]
    fn empty_input_is_no_bytes() {
        assert_eq!(parse("").unwrap(), Vec::<u8>::new());
        assert_eq!(parse("   \n").unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn an_odd_group_is_rejected_with_its_position() {
        assert_eq!(parse("48 656"), Err(HexError::OddLength { at: 3 }));
        assert_eq!(parse("0x1"), Err(HexError::OddLength { at: 0 }));
    }

    #[test]
    fn an_invalid_digit_is_rejected_with_its_position() {
        assert_eq!(
            parse("48 6g"),
            Err(HexError::InvalidDigit { found: 'g', at: 4 })
        );
        assert_eq!(
            parse("ß0"),
            Err(HexError::InvalidDigit { found: 'ß', at: 0 })
        );
        assert_eq!(
            parse("0x"),
            Err(HexError::InvalidDigit { found: 'x', at: 1 })
        );
    }

    #[test]
    fn formats_uppercase_pairs() {
        assert_eq!(format(b"Hello"), "48 65 6C 6C 6F");
        assert_eq!(format(&[]), "");
        assert_eq!(format(&[0, 255]), "00 FF");
    }

    #[test]
    fn dump_lines_line_up() {
        assert_eq!(
            dump_line(0, b"Hello\r\n"),
            std::format!("0000  48 65 6C 6C 6F 0D 0A{}  |Hello..|", " ".repeat(27))
        );
        let full: Vec<u8> = (0x41..0x51).collect();
        assert_eq!(
            dump_line(0x10, &full),
            "0010  41 42 43 44 45 46 47 48 49 4A 4B 4C 4D 4E 4F 50  |ABCDEFGHIJKLMNOP|"
        );
        assert_eq!(
            dump_line(0, b"Hello").find('|'),
            dump_line(0, &full).find('|')
        );
    }

    #[test]
    fn every_byte_value_round_trips() {
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(parse(&format(&all)).unwrap(), all);
    }
}
