//! Conversion between byte offsets and LSP positions.
//!
//! LSP counts characters in UTF-16 code units unless client and server agree
//! on UTF-8. The server offers UTF-8 when the client supports it (Helix,
//! Neovim, Zed…) and falls back to UTF-16 (VS Code, Sublime…), so text with
//! accents or emoji is positioned correctly in every editor.

use tower_lsp_server::ls_types::{Position, Range};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Encoding {
    Utf8,
    #[default]
    Utf16,
}

impl Encoding {
    /// Column of byte `offset` in `line`.
    pub fn column(self, line: &str, offset: usize) -> u32 {
        let offset = floor_char_boundary(line, offset.min(line.len()));
        match self {
            Encoding::Utf8 => offset as u32,
            Encoding::Utf16 => line[..offset].encode_utf16().count() as u32,
        }
    }

    /// Byte offset of `column` in `line` (clamped to the line).
    pub fn offset(self, line: &str, column: u32) -> usize {
        match self {
            Encoding::Utf8 => floor_char_boundary(line, (column as usize).min(line.len())),
            Encoding::Utf16 => {
                let mut units = 0u32;
                for (i, c) in line.char_indices() {
                    if units >= column {
                        return i;
                    }
                    units += c.len_utf16() as u32;
                }
                line.len()
            }
        }
    }

    pub fn range(self, line_no: usize, line: &str, start: usize, end: usize) -> Range {
        Range {
            start: Position {
                line: line_no as u32,
                character: self.column(line, start),
            },
            end: Position {
                line: line_no as u32,
                character: self.column(line, end),
            },
        }
    }
}

fn floor_char_boundary(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let line = "atb 'é👩🏽‍💻' x";
        for enc in [Encoding::Utf8, Encoding::Utf16] {
            for (i, _) in line.char_indices() {
                assert_eq!(enc.offset(line, enc.column(line, i)), i);
            }
        }
        assert_eq!(Encoding::Utf16.column(line, line.len()), 16);
        assert_eq!(Encoding::Utf16.offset(line, 999), line.len());
    }
}
