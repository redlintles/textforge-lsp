//! A lossless, span-preserving lexer for one line of a `.textforge` pipeline.
//!
//! The authoritative parser is `textforge::text::reader::read_from_text`, which
//! the language server uses for diagnostics. That parser only answers "does the
//! line parse?", so editor features (completion, hover, highlighting) need the
//! byte range of every word, including on lines that are still being typed and
//! do not parse yet. This lexer follows the same rules as
//! `textforge::text::line_parser::split_line` and never fails.

/// How a line is classified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineKind {
    /// Empty or whitespace only.
    Blank,
    /// A whole-line comment (`//` or `#`).
    Comment,
    /// An instruction line.
    Instruction,
}

/// One word of an instruction, with its position in the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// Byte offset of the first character (quotes included).
    pub start: usize,
    /// Byte offset one past the last character.
    pub end: usize,
    /// The value after removing quotes and escapes.
    pub value: String,
    /// The word was (at least partly) quoted.
    pub quoted: bool,
    /// The word has an opening quote with no closing one.
    pub unterminated: bool,
}

/// A lexed line.
#[derive(Debug, Clone)]
pub struct LexedLine {
    pub kind: LineKind,
    pub words: Vec<Word>,
    /// Byte offset of the `;` that ends the instruction, if any.
    pub semicolon: Option<usize>,
    /// Byte offset where a trailing or whole-line comment starts.
    pub comment: Option<usize>,
}

impl LexedLine {
    /// Index of the word containing byte `offset` (inclusive of its end, so a
    /// cursor right after a word is "in" it).
    pub fn word_at(&self, offset: usize) -> Option<usize> {
        self.words
            .iter()
            .position(|w| w.start <= offset && offset <= w.end)
    }
}

/// Lexes one line (without its line terminator).
pub fn lex_line(line: &str) -> LexedLine {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    if trimmed.trim_end().is_empty() {
        return LexedLine {
            kind: LineKind::Blank,
            words: vec![],
            semicolon: None,
            comment: None,
        };
    }
    if trimmed.starts_with("//") || trimmed.starts_with('#') {
        return LexedLine {
            kind: LineKind::Comment,
            words: vec![],
            semicolon: None,
            comment: Some(indent),
        };
    }

    let (semicolon, comment) = find_terminator(line);
    let body_end = semicolon.or(comment).unwrap_or(line.trim_end().len());
    let (words, hash_comment) = split_words(&line[..body_end]);
    let comment = comment.or(hash_comment);
    LexedLine {
        kind: LineKind::Instruction,
        words,
        semicolon,
        comment,
    }
}

/// Finds the `;` that ends the instruction and where a trailing comment starts,
/// with the same rules as the TextForge reader: a line that ends with `;` ends
/// there; otherwise the first unquoted `;` followed by `//` or `#` ends it.
fn find_terminator(line: &str) -> (Option<usize>, Option<usize>) {
    let trimmed_end = line.trim_end();
    if trimmed_end.ends_with(';') {
        return (Some(trimmed_end.len() - 1), None);
    }
    let bytes = line.as_bytes();
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    for (index, &byte) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, byte) {
            (Some(b'\''), b'\'') | (Some(b'"'), b'"') => quote = None,
            (Some(b'"'), b'\\') | (None, b'\\') => escaped = true,
            (None, b'\'' | b'"') => quote = Some(byte),
            (None, b';') => {
                let rest = &line[index + 1..];
                let rest_trimmed = rest.trim_start();
                if rest_trimmed.starts_with("//") || rest_trimmed.starts_with('#') {
                    let comment = index + 1 + (rest.len() - rest_trimmed.len());
                    return (Some(index), Some(comment));
                }
            }
            (None, b'/') if line[index..].starts_with("//") && is_word_start(line, index) => {
                // `tua // note` without `;`: not valid TextForge, but treat
                // the rest as a comment for editor features.
                return (None, Some(index));
            }
            _ => {}
        }
    }
    (None, None)
}

fn is_word_start(line: &str, index: usize) -> bool {
    index == 0 || line[..index].ends_with(char::is_whitespace)
}

/// Splits the instruction body into words. Returns the words and the start of
/// a `#` comment, if one starts a word.
fn split_words(body: &str) -> (Vec<Word>, Option<usize>) {
    let mut words = Vec::new();
    let mut chars = body.char_indices().peekable();
    let mut current: Option<Word> = None;
    let mut expr_depth = 0usize;

    while let Some((i, c)) = chars.next() {
        if c.is_whitespace() && expr_depth == 0 {
            if let Some(w) = current.take() {
                words.push(w);
            }
            continue;
        }
        let word = current.get_or_insert_with(|| Word {
            start: i,
            end: i,
            value: String::new(),
            quoted: false,
            unterminated: false,
        });
        match c {
            '#' if word.start == i => {
                return (finish(words, None), Some(i));
            }
            '\'' => {
                word.quoted = true;
                let mut closed = false;
                for (_, c) in chars.by_ref() {
                    if c == '\'' {
                        closed = true;
                        break;
                    }
                    word.value.push(c);
                }
                word.unterminated |= !closed;
            }
            '"' => {
                word.quoted = true;
                let mut closed = false;
                while let Some((_, c)) = chars.next() {
                    match c {
                        '"' => {
                            closed = true;
                            break;
                        }
                        '\\' => match chars.next() {
                            Some((_, 'n')) => word.value.push('\n'),
                            Some((_, 't')) => word.value.push('\t'),
                            Some((_, 'r')) => word.value.push('\r'),
                            Some((_, '0')) => word.value.push('\0'),
                            Some((_, e @ ('\\' | '"' | '$' | '`'))) => word.value.push(e),
                            Some((_, e)) => {
                                word.value.push('\\');
                                word.value.push(e);
                            }
                            None => break,
                        },
                        c => word.value.push(c),
                    }
                }
                word.unterminated |= !closed;
            }
            '\\' => {
                if let Some((_, e)) = chars.next() {
                    word.value.push(e);
                }
            }
            '[' if body[i..].starts_with("[[") && body[i + 2..].contains("]]") => {
                chars.next();
                word.value.push_str("[[");
                expr_depth += 1;
            }
            ']' if expr_depth > 0 && body[i..].starts_with("]]") => {
                chars.next();
                word.value.push_str("]]");
                expr_depth -= 1;
            }
            c => word.value.push(c),
        }
        let next = chars.peek().map(|&(j, _)| j).unwrap_or(body.len());
        if let Some(w) = current.as_mut() {
            w.end = next;
        }
    }
    (finish(words, current), None)
}

fn finish(mut words: Vec<Word>, current: Option<Word>) -> Vec<Word> {
    if let Some(w) = current {
        words.push(w);
    }
    // `end` is set to the start of the next char, which may include trailing
    // whitespace consumed inside quotes; clamp nothing else.
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(line: &str) -> Vec<String> {
        lex_line(line).words.into_iter().map(|w| w.value).collect()
    }

    #[test]
    fn splits_like_textforge() {
        assert_eq!(
            values("raw 'old name' 'new name';"),
            ["raw", "old name", "new name"]
        );
        assert_eq!(values("raw \"\\s+\" \"\\n\";"), ["raw", "\\s+", "\n"]);
        assert_eq!(
            values("onln [[__COUNTER__ + 1]] apply tbs;"),
            ["onln", "[[__COUNTER__ + 1]]", "apply", "tbs"]
        );
        assert_eq!(values("ate a;b;"), ["ate", "a;b"]);
        assert_eq!(values("ate x; // note"), ["ate", "x"]);
        assert_eq!(values("ate 'a; // b'; // note"), ["ate", "a; // b"]);
    }

    #[test]
    fn classifies_lines() {
        assert_eq!(lex_line("   ").kind, LineKind::Blank);
        assert_eq!(lex_line("// hi").kind, LineKind::Comment);
        assert_eq!(lex_line("#!/usr/bin/env txf").kind, LineKind::Comment);
        let l = lex_line("  tua;");
        assert_eq!(l.kind, LineKind::Instruction);
        assert_eq!(l.semicolon, Some(5));
        assert_eq!((l.words[0].start, l.words[0].end), (2, 5));
    }

    #[test]
    fn spans_cover_quotes() {
        let l = lex_line("atb 'a b' c");
        assert_eq!((l.words[1].start, l.words[1].end), (4, 9));
        assert_eq!(l.semicolon, None);
        let l = lex_line("atb 'unterminated");
        assert!(l.words[1].unterminated);
    }
}
