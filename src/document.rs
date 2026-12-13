//! An open `.textforge` document and everything the server knows about it.

use crate::{
    catalog::{BUILTINS, CATALOG, Instruction, ParamKind},
    lexer::{LexedLine, LineKind, Word, lex_line},
};

/// The role of one word (or of the word about to be typed) in an instruction.
#[derive(Debug, Clone, Copy)]
pub enum Slot<'a> {
    /// An instruction name; `parent` is the instruction that nests it.
    Mnemonic {
        parent: Option<(&'a Instruction, usize)>,
    },
    /// Parameter `index` of `instr`.
    Param {
        instr: &'a Instruction,
        index: usize,
    },
    /// A word after the last parameter of `instr`.
    Extra { instr: &'a Instruction },
    /// After an unknown instruction name: nothing is known.
    Unknown,
}

/// Finds the role of word `target` (which may be `words.len()`, the word that
/// is about to be typed). `mnemonic_of` gives the value of a word.
pub fn slot_at<'a>(words: &[Word], target: usize) -> Slot<'a> {
    let mut parent: Option<(&'a Instruction, usize)> = None;
    let mut i = 0;
    loop {
        if i == target {
            return Slot::Mnemonic { parent };
        }
        let Some(word) = words.get(i) else {
            return Slot::Unknown;
        };
        let Some(instr) = CATALOG.get(&word.value) else {
            return Slot::Unknown;
        };
        let mut next = i + 1;
        let mut nested = false;
        for (index, p) in instr.params.iter().enumerate() {
            if p.kind == ParamKind::Instruction {
                parent = Some((instr, index));
                i = next;
                nested = true;
                break;
            }
            if next == target {
                return Slot::Param { instr, index };
            }
            next += 1;
        }
        if !nested {
            return if target >= next {
                Slot::Extra { instr }
            } else {
                Slot::Unknown
            };
        }
    }
}

/// The instruction names of a line, outermost first: `(word index, instruction)`.
pub fn chain(words: &[Word]) -> Vec<(usize, Option<&'static Instruction>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(word) = words.get(i) {
        let instr = CATALOG.get(&word.value);
        out.push((i, instr));
        let Some(instr) = instr else { break };
        match instr.nested_param() {
            Some(n) => i += 1 + n,
            None => break,
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefKind {
    /// `var` (mutable) or `val`, or the target of `eval … in`.
    Variable { mutable: bool },
    /// `blk {name} assoc …`
    Block,
    /// `rmapd {map} add …`
    Map,
}

/// A name defined by the pipeline.
#[derive(Debug, Clone)]
pub struct Definition {
    pub kind: DefKind,
    pub name: String,
    pub line: usize,
    /// Byte range of the name in the line.
    pub start: usize,
    pub end: usize,
    /// The instruction that defines it (the whole line, trimmed).
    pub source: String,
}

/// A use of a name.
#[derive(Debug, Clone)]
pub struct Reference {
    pub kind: DefKind,
    pub name: String,
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

pub struct Document {
    pub lines: Vec<String>,
    pub lexed: Vec<LexedLine>,
    pub definitions: Vec<Definition>,
    pub references: Vec<Reference>,
}

impl Document {
    pub fn new(text: String) -> Self {
        let mut lines: Vec<String> = text
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect();
        if let Some(first) = lines.first_mut()
            && let Some(rest) = first.strip_prefix('\u{feff}')
        {
            // A BOM is one UTF-16 unit wide, like a space: positions stay right.
            *first = format!(" {rest}");
        }
        let lexed: Vec<LexedLine> = lines.iter().map(|l| lex_line(l)).collect();
        let mut doc = Document {
            lines,
            lexed,
            definitions: vec![],
            references: vec![],
        };
        doc.index_names();
        doc
    }

    /// Collects definitions and references of variables, blocks and maps.
    fn index_names(&mut self) {
        for (line_no, lexed) in self.lexed.iter().enumerate() {
            if lexed.kind != LineKind::Instruction {
                continue;
            }
            let line = &self.lines[line_no];
            let words = &lexed.words;
            for (wi, instr) in chain(words) {
                let Some(instr) = instr else { continue };
                let arg = |n: usize| words.get(wi + 1 + n);
                let mut def = |kind, w: &Word| {
                    if !w.value.is_empty() && !w.value.contains("{{") {
                        self.definitions.push(Definition {
                            kind,
                            name: w.value.clone(),
                            line: line_no,
                            start: w.start,
                            end: w.end,
                            source: line.trim().to_string(),
                        });
                    }
                };
                match instr.mnemonic.as_str() {
                    "var" => arg(0)
                        .into_iter()
                        .for_each(|w| def(DefKind::Variable { mutable: true }, w)),
                    "val" => arg(0)
                        .into_iter()
                        .for_each(|w| def(DefKind::Variable { mutable: false }, w)),
                    "eval" => arg(2)
                        .into_iter()
                        .for_each(|w| def(DefKind::Variable { mutable: true }, w)),
                    "blk" => arg(0).into_iter().for_each(|w| def(DefKind::Block, w)),
                    "rmapd" => arg(0).into_iter().for_each(|w| def(DefKind::Map, w)),
                    _ => {}
                }
                let mut reference = |kind, w: &Word| {
                    if !w.value.is_empty() && !w.value.contains("{{") {
                        self.references.push(Reference {
                            kind,
                            name: w.value.clone(),
                            line: line_no,
                            start: w.start,
                            end: w.end,
                        });
                    }
                };
                match instr.mnemonic.as_str() {
                    "mutv" => arg(0)
                        .into_iter()
                        .for_each(|w| reference(DefKind::Variable { mutable: true }, w)),
                    "cblk" => arg(0)
                        .into_iter()
                        .for_each(|w| reference(DefKind::Block, w)),
                    "rmape" => arg(0).into_iter().for_each(|w| reference(DefKind::Map, w)),
                    _ => {}
                }
            }
            // `{{name}}` and names inside `[[ … ]]`, anywhere in the line's words.
            for w in words {
                let raw = &line[w.start..w.end];
                for (s, e, name) in template_names(raw) {
                    self.references.push(Reference {
                        kind: DefKind::Variable { mutable: true },
                        name,
                        line: line_no,
                        start: w.start + s,
                        end: w.start + e,
                    });
                }
            }
        }
    }

    pub fn definitions_of(&self, kind: DefKind, name: &str) -> impl Iterator<Item = &Definition> {
        self.definitions
            .iter()
            .filter(move |d| same_kind(d.kind, kind) && d.name == name)
    }

    /// Distinct names of definitions of a kind, with their first definition.
    pub fn names(&self, pred: impl Fn(DefKind) -> bool) -> Vec<&Definition> {
        let mut seen = std::collections::HashSet::new();
        self.definitions
            .iter()
            .filter(|d| {
                pred(d.kind) && seen.insert((d.name.as_str(), std::mem::discriminant(&d.kind)))
            })
            .collect()
    }

    /// The name (definition or reference) under a byte offset of a line.
    pub fn name_at(&self, line: usize, offset: usize) -> Option<(DefKind, String, usize, usize)> {
        self.references
            .iter()
            .filter(|r| r.line == line && r.start <= offset && offset <= r.end)
            .map(|r| (r.kind, r.name.clone(), r.start, r.end))
            .chain(
                self.definitions
                    .iter()
                    .filter(|d| d.line == line && d.start <= offset && offset <= d.end)
                    .map(|d| (d.kind, d.name.clone(), d.start, d.end)),
            )
            .min_by_key(|(_, _, s, e)| e - s)
    }
}

pub fn same_kind(a: DefKind, b: DefKind) -> bool {
    std::mem::discriminant(&a) == std::mem::discriminant(&b)
}

pub fn is_builtin(name: &str) -> bool {
    BUILTINS.iter().any(|(b, _)| *b == name)
}

/// Variable names read in a raw word: `{{name}}` (the inner range) and
/// identifiers inside `[[ … ]]`. Returns `(start, end, name)` byte ranges.
pub fn template_names(raw: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i..].starts_with(b"{{")
            && (i == 0 || bytes[i - 1] != b'\\')
            && let Some(close) = raw[i + 2..].find("}}")
        {
            let inner = &raw[i + 2..i + 2 + close];
            let name = inner.trim();
            if is_identifier(name) {
                let s = i + 2 + (inner.len() - inner.trim_start().len());
                out.push((s, s + name.len(), name.to_string()));
            }
            i += 4 + close;
            continue;
        }
        if bytes[i..].starts_with(b"[[")
            && let Some(close) = raw[i + 2..].find("]]")
        {
            let inner_start = i + 2;
            let inner = &raw[inner_start..inner_start + close];
            let mut j = 0;
            let ib = inner.as_bytes();
            while j < ib.len() {
                let c = ib[j];
                if c == b'\'' || c == b'"' {
                    // Skip string literals inside expressions.
                    let q = c;
                    j += 1;
                    while j < ib.len() && ib[j] != q {
                        j += 1;
                    }
                    j += 1;
                    continue;
                }
                if c.is_ascii_alphabetic() || c == b'_' {
                    let s = j;
                    while j < ib.len() && (ib[j].is_ascii_alphanumeric() || ib[j] == b'_') {
                        j += 1;
                    }
                    let ident = &inner[s..j];
                    // Function calls such as `len(x)` are not variables.
                    let is_call = inner[j..].trim_start().starts_with('(');
                    if !is_call && !matches!(ident, "true" | "false" | "and" | "or" | "not") {
                        out.push((inner_start + s, inner_start + j, ident.to_string()));
                    }
                    continue;
                }
                j += 1;
            }
            i = inner_start + close + 2;
            continue;
        }
        i += 1;
    }
    out
}

pub fn is_identifier(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(f) if f.is_ascii_alphabetic() || f == '_')
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<Word> {
        lex_line(line).words
    }

    #[test]
    fn slots_follow_nesting() {
        let w = words("ifdc 'x' do rnw a b");
        assert!(matches!(slot_at(&w, 0), Slot::Mnemonic { parent: None }));
        assert!(matches!(slot_at(&w, 1), Slot::Param { index: 0, .. }));
        assert!(matches!(slot_at(&w, 2), Slot::Param { index: 1, .. }));
        assert!(matches!(slot_at(&w, 3), Slot::Mnemonic { parent: Some(_) }));
        match slot_at(&w, 5) {
            Slot::Param { instr, index } => {
                assert_eq!((instr.mnemonic.as_str(), index), ("rnw", 1))
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(slot_at(&w, 7), Slot::Extra { .. }));
        assert!(matches!(slot_at(&words("zzz a"), 1), Slot::Unknown));
    }

    #[test]
    fn indexes_names() {
        let doc = Document::new(
            "var who = world;\nval k = 1;\nate '{{who}} [[k + 1]]';\nblk tidy assoc tbs;\ncblk tidy;\nrmapd m add a b;\nrmape m;\nmutv who = x;\n"
                .into(),
        );
        let names: Vec<_> = doc
            .definitions
            .iter()
            .map(|d| (d.name.as_str(), d.kind))
            .collect();
        assert!(names.contains(&("who", DefKind::Variable { mutable: true })));
        assert!(names.contains(&("k", DefKind::Variable { mutable: false })));
        assert!(names.contains(&("tidy", DefKind::Block)));
        assert!(names.contains(&("m", DefKind::Map)));
        let refs: Vec<_> = doc.references.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(refs, ["who", "k", "tidy", "m", "who"]);
        let (_, name, ..) = doc.name_at(2, 7).unwrap();
        assert_eq!(name, "who");
    }

    #[test]
    fn template_names_skip_calls_and_strings() {
        let names: Vec<_> = template_names("[[len('abc') + x * __COUNTER__]]")
            .into_iter()
            .map(|n| n.2)
            .collect();
        assert_eq!(names, ["x", "__COUNTER__"]);
        assert!(template_names("\\{{literal}}").is_empty());
    }
}
