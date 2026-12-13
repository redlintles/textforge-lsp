//! The instruction catalog: every TextForge instruction with its syntax,
//! parameter types and documentation.
//!
//! Parameter types come at runtime from the crate's own `TOKEN_TABLE`, the
//! table its parser uses, so they can never disagree with the parser.
//! Documentation (`data/instructions.json`) is generated from the crate's
//! rustdoc by `cargo run --example gen_docs`.

use std::{collections::HashMap, sync::LazyLock};

use serde::Deserialize;
use textforge::globals::table::{QuerySource, QueryTarget, SyntaxToken, TOKEN_TABLE, TargetValue};

/// What a parameter slot holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamKind {
    /// Free text (may contain `{{var}}` and `[[expr]]`).
    Text,
    /// A non-negative integer (or an expression / variable).
    Number,
    /// A fixed keyword such as `do`, `apply` or `=`.
    Keyword(&'static str),
    /// A nested instruction, which takes the rest of the line.
    Instruction,
}

#[derive(Debug, Clone)]
pub struct Param {
    /// The name shown in the syntax, without braces (`pattern`), or the
    /// keyword itself.
    pub name: String,
    pub kind: ParamKind,
    /// Byte range of this parameter inside [`Instruction::syntax`].
    pub label: (usize, usize),
}

#[derive(Debug, Clone)]
pub struct Instruction {
    pub mnemonic: String,
    /// `transform` (changes the text) or `instruction` (controls the run).
    pub kind: String,
    pub category: String,
    /// `rnw {pattern} {text} {n};`
    pub syntax: String,
    pub summary: String,
    /// Full Markdown documentation.
    pub docs: String,
    pub url: String,
    pub params: Vec<Param>,
}

impl Instruction {
    pub fn is_transform(&self) -> bool {
        self.kind == "transform"
    }

    /// Index of the first parameter that is a nested instruction.
    pub fn nested_param(&self) -> Option<usize> {
        self.params
            .iter()
            .position(|p| p.kind == ParamKind::Instruction)
    }

    /// The Markdown shown on hover and in completion details.
    pub fn markdown(&self) -> String {
        let kind = if self.is_transform() {
            "transform"
        } else {
            "control instruction"
        };
        let mut md = format!(
            "```textforge\n{}\n```\n**{}** — {}\n\n*{} · {}*",
            self.syntax, self.mnemonic, self.summary, self.category, kind
        );
        let params: Vec<String> = self
            .params
            .iter()
            .filter(|p| !matches!(p.kind, ParamKind::Keyword(_)))
            .map(|p| {
                let (ty, meaning) = param_meaning(self, p);
                format!("- `{}` — *{}*. {}", p.name, ty, meaning)
            })
            .collect();
        if !params.is_empty() {
            md.push_str("\n\n**Parameters**\n\n");
            md.push_str(&params.join("\n"));
        }
        if !self.docs.trim().is_empty() {
            md.push_str("\n\n---\n\n");
            md.push_str(&self.docs);
        }
        md.push_str(&format!("\n\n[Documentation on docs.rs]({})", self.url));
        md
    }
}

/// The type of a parameter and what it means, from its name in the syntax.
pub fn param_meaning(instr: &Instruction, p: &Param) -> (&'static str, String) {
    let m = instr.mnemonic.as_str();
    let replaces = matches!(m, "raw" | "rfw" | "rlw" | "rnw" | "rcw" | "rmapd");
    let (ty, meaning): (&str, &str) = match (p.kind.clone(), p.name.as_str()) {
        (ParamKind::Instruction, _) => (
            "instruction",
            "Any instruction, written until the end of the line (without its own `;`).",
        ),
        (ParamKind::Number, "index") => (
            "number (base 0)",
            "Position of a character or word; the first is 0.",
        ),
        (ParamKind::Number, "line") => ("number (base 0)", "Line number; the first line is 0."),
        (ParamKind::Number, "start") => (
            "number (base 0)",
            "First position of the range (inclusive).",
        ),
        (ParamKind::Number, "end") => (
            "number (base 0)",
            "Last position of the range (inclusive); past the end means the last one.",
        ),
        (ParamKind::Number, "times") => ("number", "How many times."),
        (ParamKind::Number, "n") => ("number (base 0)", "Which match: 0 is the first."),
        (ParamKind::Number, "count") => ("number", "How many matches, from left to right."),
        (ParamKind::Number, "length") => ("number", "Target length, in characters."),
        (ParamKind::Number, _) => ("number", "A non-negative integer."),
        (_, "pattern") => (
            "regular expression",
            "A regular expression (Rust `regex` syntax). Quote it when it has spaces; inside double quotes `\\n` and `\\t` are control characters.",
        ),
        (_, "text") if replaces => (
            "replacement template",
            "Replacement text: `$1` and `${name}` insert capture groups, `$$` is a literal `$`.",
        ),
        (_, "text") => ("text", "Text; quote it when it has spaces."),
        (_, "file") => ("file path", "Path of a file to read or write."),
        (_, "pipeline") => (
            "pipeline file path",
            "A `.textforge`/`.tft` (or bytecode) file, resolved against the folder of this file and loaded with this pipeline.",
        ),
        (_, "name") if matches!(m, "blk" | "cblk") => (
            "block name",
            "Name of a block: `blk` adds instructions to it and `cblk` runs them.",
        ),
        (_, "name") => (
            "variable name",
            "Letters, digits and `_`, not starting with a digit. Read it later with `{{name}}` or by name inside `[[ ]]`.",
        ),
        (_, "map") => (
            "replacement map name",
            "Name of a map: `rmapd` adds rules to it and `rmape` applies them.",
        ),
        (_, "value") => (
            "text",
            "The value to store, as text; it may use `{{ }}` and `[[ ]]`.",
        ),
        (_, "expression") => (
            "expression",
            "Evaluated with TextForge's expression language: variables by name, numbers, `'text'`, operators and functions such as `len`.",
        ),
        (_, "mode") => (
            "Unicode normalization form",
            "One of `nfc`, `nfd`, `nfkc` or `nfkd`.",
        ),
        (_, "separator") => ("text", "Placed between the joined pieces."),
        _ => ("text", "Text; quote it when it has spaces."),
    };
    let extra = if p.kind == ParamKind::Number {
        " Also accepts `{{var}}` and `[[expression]]`."
    } else if p.kind == ParamKind::Text
        && !matches!(p.name.as_str(), "name" | "map" | "expression" | "mode")
    {
        " Accepts `{{var}}` and `[[expression]]`."
    } else {
        ""
    };
    (ty, format!("{meaning}{extra}"))
}

#[derive(Deserialize)]
struct RawCatalog {
    textforge_version: String,
    instructions: Vec<RawInstruction>,
}

#[derive(Deserialize)]
struct RawInstruction {
    mnemonic: String,
    kind: String,
    category: String,
    syntax: String,
    summary: String,
    docs: String,
    url: String,
}

pub struct Catalog {
    pub textforge_version: String,
    pub instructions: Vec<Instruction>,
    by_name: HashMap<String, usize>,
}

impl Catalog {
    pub fn get(&self, mnemonic: &str) -> Option<&Instruction> {
        self.by_name.get(mnemonic).map(|&i| &self.instructions[i])
    }

    /// Known mnemonics closest to `word`, best first.
    pub fn suggestions(&self, word: &str) -> Vec<&str> {
        let mut scored: Vec<(usize, &str)> = self
            .instructions
            .iter()
            .map(|i| (levenshtein(word, &i.mnemonic), i.mnemonic.as_str()))
            .filter(|(d, m)| *d <= 2.max(word.len() / 3) && *d < m.len().max(word.len()))
            .collect();
        scored.sort();
        // Only the closest matches: `tuaa` suggests `tua`, not every 2-edit name.
        let best = scored.first().map(|s| s.0).unwrap_or(0);
        scored
            .into_iter()
            .take_while(|(d, _)| *d <= best)
            .take(3)
            .map(|(_, m)| m)
            .collect()
    }
}

pub static CATALOG: LazyLock<Catalog> = LazyLock::new(load);

fn load() -> Catalog {
    let raw: RawCatalog = serde_json::from_str(include_str!("../data/instructions.json"))
        .expect("data/instructions.json is valid");
    let mut instructions = Vec::new();
    for r in raw.instructions {
        let Some(syntax_defs) = table_syntax(&r.mnemonic) else {
            // Documented but not registered: the crate cannot parse it, so
            // offering it would only produce errors.
            continue;
        };
        let params = build_params(&r.syntax, &r.mnemonic, &syntax_defs);
        instructions.push(Instruction {
            mnemonic: r.mnemonic,
            kind: r.kind,
            category: r.category,
            syntax: r.syntax,
            summary: r.summary,
            docs: r.docs,
            url: r.url,
            params,
        });
    }
    let by_name = instructions
        .iter()
        .enumerate()
        .map(|(i, x)| (x.mnemonic.clone(), i))
        .collect();
    Catalog {
        textforge_version: raw.textforge_version,
        instructions,
        by_name,
    }
}

/// The parameter types the TextForge parser expects for `mnemonic`, without
/// the parts that are never written in text (`Pipeline`).
pub fn table_syntax(mnemonic: &str) -> Option<Vec<SyntaxToken>> {
    match TOKEN_TABLE.find((
        QuerySource::Identifier(mnemonic.to_string().into()),
        QueryTarget::Syntax,
    )) {
        Ok(TargetValue::Syntax(defs)) => Some(
            defs.iter()
                .map(|d| d.token)
                .filter(|t| !matches!(t, SyntaxToken::Pipeline))
                .collect(),
        ),
        _ => None,
    }
}

/// Pairs the words of the documented syntax (`ifdc {text} do {instruction};`)
/// with the parser's types.
fn build_params(syntax: &str, mnemonic: &str, defs: &[SyntaxToken]) -> Vec<Param> {
    // Byte ranges of the words after the mnemonic.
    let body = syntax.trim_end_matches(';');
    let mut ranges = Vec::new();
    let mut offset = 0;
    for word in body.split(' ') {
        if !word.is_empty() {
            ranges.push((offset, offset + word.len(), word));
        }
        offset += word.len() + 1;
    }
    let ranges: Vec<_> = ranges.into_iter().skip(1).collect();

    defs.iter()
        .enumerate()
        .map(|(i, token)| {
            let (label, written) = ranges
                .get(i)
                .map(|&(s, e, w)| ((s, e), w.trim_matches(|c| c == '{' || c == '}').to_string()))
                .unwrap_or(((0, mnemonic.len()), format!("arg{i}")));
            let kind = match token {
                SyntaxToken::Usize => ParamKind::Number,
                SyntaxToken::Token => ParamKind::Instruction,
                SyntaxToken::Literal(l) => ParamKind::Keyword(l),
                _ => ParamKind::Text,
            };
            let name = match kind {
                ParamKind::Keyword(l) => l.to_string(),
                _ => written,
            };
            Param { name, kind, label }
        })
        .collect()
}

pub fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != *cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Built-in read-only variables, with a description.
pub const BUILTINS: &[(&str, &str)] = &[
    (
        "__PIPELINE_NAME__",
        "Name of the running pipeline (the outer one inside `ppjn`).",
    ),
    (
        "__TEXTFORGE_VERSION__",
        "Version of the TextForge library running the pipeline.",
    ),
    (
        "__INPUT_FILE__",
        "Path of the input file being processed (empty for strings).",
    ),
    (
        "__LEN_CHARS__",
        "Number of characters (Unicode scalar values) of the text the instruction receives.",
    ),
    (
        "__LINES__",
        "Number of lines of the text the instruction receives.",
    ),
    (
        "__COUNTER__",
        "Iteration index inside `iter`, counting from 0. Read it in `[[ ]]` expressions.",
    ),
];

/// Short explanations of the keywords that appear inside instructions.
pub fn keyword_doc(keyword: &str) -> Option<&'static str> {
    Some(match keyword {
        "do" => {
            "`ifdc {text} do {instruction};` — the instruction after `do` runs only when the text contains `text`."
        }
        "assoc" => {
            "`blk {name} assoc {instruction};` — associates the instruction after `assoc` with block `name`; run the block with `cblk`."
        }
        "=" => "Assignment: `var`/`val`/`mutv {name} = {value};`.",
        "in" => {
            "`eval {expression} in {name};` — stores the result of the expression in variable `name`."
        }
        "times" => {
            "`iter {times} times {instruction};` — repeats the instruction; `__COUNTER__` counts from 0."
        }
        "apply" => {
            "`onln`/`onck`/`onlni … apply {instruction};` — runs the instruction only on that section of the text."
        }
        "add" => {
            "`rmapd {map} add {pattern} {text};` — adds a rule to the replacement map; apply it with `rmape`."
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_matches_the_parser() {
        let c = &*CATALOG;
        assert!(
            c.instructions.len() >= 80,
            "only {} instructions",
            c.instructions.len()
        );
        for i in &c.instructions {
            let written = i.syntax.trim_end_matches(';').split(' ').count() - 1;
            assert_eq!(
                written,
                i.params.len(),
                "syntax of `{}` disagrees with the parser",
                i.mnemonic
            );
        }
        let rnw = c.get("rnw").unwrap();
        assert_eq!(
            rnw.params
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["pattern", "text", "n"]
        );
        assert_eq!(rnw.params[2].kind, ParamKind::Number);
        let ifdc = c.get("ifdc").unwrap();
        assert_eq!(ifdc.params[1].kind, ParamKind::Keyword("do"));
        assert_eq!(ifdc.params[2].kind, ParamKind::Instruction);
        assert_eq!(
            &ifdc.syntax[ifdc.params[0].label.0..ifdc.params[0].label.1],
            "{text}"
        );
    }

    #[test]
    fn suggests_close_mnemonics() {
        assert_eq!(CATALOG.suggestions("tuaa").first(), Some(&"tua"));
        assert!(CATALOG.suggestions("zzzzzzzz").is_empty());
    }
}
