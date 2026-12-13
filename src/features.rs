//! Language features, as pure functions of a [`Document`] and a position.
//! The server (`server.rs`) only stores documents and routes requests here.

use std::path::Path;

use serde_json::json;
use tower_lsp_server::ls_types::*;

use textforge::parser::{
    params::TextForgeParamTypes,
    resolve_var::{TokenWrapper, ValType},
};

use crate::{
    catalog::{BUILTINS, CATALOG, Instruction, ParamKind, keyword_doc},
    document::{DefKind, Document, Slot, chain, is_builtin, same_kind, slot_at},
    lexer::{LexedLine, LineKind},
    position::Encoding,
};

/// Client abilities that change what the server sends.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClientCaps {
    pub encoding: Encoding,
    pub snippets: bool,
}

/// Where the cursor is in a line: the word it is in (or the word about to be
/// typed) and its role.
struct Cursor<'a> {
    lexed: &'a LexedLine,
    line: &'a str,
    offset: usize,
    /// Index of the word, `words.len()` for a new word.
    index: usize,
    /// Start of the word being typed (or `offset` for a new word).
    word_start: usize,
    in_word: bool,
}

fn cursor<'a>(doc: &'a Document, line_no: usize, offset: usize) -> Option<Cursor<'a>> {
    let lexed = doc.lexed.get(line_no)?;
    let line = doc.lines.get(line_no)?.as_str();
    if lexed.kind == LineKind::Comment {
        return None;
    }
    if lexed.semicolon.is_some_and(|s| offset > s) || lexed.comment.is_some_and(|c| offset > c) {
        return None;
    }
    let (index, word_start, in_word) = match lexed.word_at(offset) {
        Some(i) => (i, lexed.words[i].start, true),
        None => (
            lexed.words.iter().filter(|w| w.end < offset).count(),
            offset,
            false,
        ),
    };
    Some(Cursor {
        lexed,
        line,
        offset,
        index,
        word_start,
        in_word,
    })
}

// ---------------------------------------------------------------- completion

pub fn completion(
    doc: &Document,
    path: Option<&Path>,
    pos: Position,
    caps: ClientCaps,
) -> Vec<CompletionItem> {
    let line_no = pos.line as usize;
    let Some(line) = doc.lines.get(line_no) else {
        return vec![];
    };
    let offset = caps.encoding.offset(line, pos.character);
    let Some(cur) = cursor(doc, line_no, offset) else {
        return vec![];
    };
    let enc = caps.encoding;
    let typed = &cur.line[cur.word_start..cur.offset];

    // Inside `{{` or `[[`: variable names.
    if let Some(items) = template_completion(doc, &cur, typed, enc, line_no) {
        return items;
    }

    let range = enc.range(line_no, cur.line, cur.word_start, cur.offset);
    let has_semicolon_after = cur.lexed.semicolon.is_some_and(|s| s >= cur.offset);
    let rest_empty = cur.line[cur.offset..]
        .trim()
        .trim_start_matches(';')
        .trim()
        .is_empty();

    match slot_at(&cur.lexed.words, cur.index) {
        Slot::Mnemonic { .. } => {
            let snippet = caps.snippets && rest_empty;
            CATALOG
                .instructions
                .iter()
                .map(|i| instruction_item(i, range, snippet, !has_semicolon_after))
                .collect()
        }
        Slot::Param { instr, index } => {
            param_completion(doc, path, instr, index, typed, range, &cur, enc, line_no)
        }
        Slot::Extra { .. } | Slot::Unknown => vec![],
    }
}

fn instruction_item(
    i: &Instruction,
    range: Range,
    snippet: bool,
    add_semicolon: bool,
) -> CompletionItem {
    let (new_text, format) = if snippet {
        (snippet_for(i, add_semicolon), InsertTextFormat::SNIPPET)
    } else {
        (i.mnemonic.clone(), InsertTextFormat::PLAIN_TEXT)
    };
    CompletionItem {
        label: i.mnemonic.clone(),
        label_details: Some(CompletionItemLabelDetails {
            detail: Some(format!(
                " {}",
                i.syntax
                    .trim_start_matches(&i.mnemonic)
                    .trim_end_matches(';')
                    .trim()
            )),
            description: Some(i.summary.replace('`', "")),
        }),
        kind: Some(if i.is_transform() {
            CompletionItemKind::FUNCTION
        } else {
            CompletionItemKind::KEYWORD
        }),
        detail: Some(i.syntax.clone()),
        documentation: Some(markdown(i.markdown())),
        filter_text: Some(i.mnemonic.clone()),
        sort_text: Some(i.mnemonic.clone()),
        insert_text_format: Some(format),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit { range, new_text })),
        ..Default::default()
    }
}

/// `rnw ${1:pattern} ${2:text} ${3:n};$0`
pub fn snippet_for(i: &Instruction, add_semicolon: bool) -> String {
    let mut s = i.mnemonic.clone();
    let mut n = 1;
    for p in &i.params {
        s.push(' ');
        match &p.kind {
            ParamKind::Keyword(k) => s.push_str(k),
            ParamKind::Instruction => {
                s.push_str(&format!("${n}"));
                return if add_semicolon { s + ";" } else { s };
            }
            _ => {
                s.push_str(&format!("${{{n}:{}}}", escape_snippet(&p.name)));
                n += 1;
            }
        }
    }
    if add_semicolon {
        s.push(';');
    }
    s.push_str("$0");
    s
}

fn escape_snippet(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('$', "\\$")
        .replace('}', "\\}")
}

#[allow(clippy::too_many_arguments)]
fn param_completion(
    doc: &Document,
    path: Option<&Path>,
    instr: &Instruction,
    index: usize,
    typed: &str,
    range: Range,
    cur: &Cursor,
    enc: Encoding,
    line_no: usize,
) -> Vec<CompletionItem> {
    let param = &instr.params[index];
    let simple = |label: &str, kind, detail: String, doc_md: Option<String>| CompletionItem {
        label: label.to_string(),
        kind: Some(kind),
        detail: Some(detail),
        documentation: doc_md.map(markdown),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit {
            range,
            new_text: label.to_string(),
        })),
        ..Default::default()
    };
    if let ParamKind::Keyword(k) = param.kind {
        return vec![simple(
            k,
            CompletionItemKind::KEYWORD,
            format!("keyword of `{}`", instr.mnemonic),
            keyword_doc(k).map(String::from),
        )];
    }
    let names = |pred: fn(DefKind) -> bool, kind, what: &str| -> Vec<CompletionItem> {
        doc.names(pred)
            .into_iter()
            .map(|d| {
                simple(
                    &d.name,
                    kind,
                    format!("{what} (line {})", d.line + 1),
                    Some(format!("```textforge\n{}\n```", d.source)),
                )
            })
            .collect()
    };
    match (instr.mnemonic.as_str(), param.name.as_str()) {
        ("cblk", _) | ("blk", "name") => names(
            |k| k == DefKind::Block,
            CompletionItemKind::FUNCTION,
            "block",
        ),
        ("rmape", _) | ("rmapd", "map") => names(
            |k| k == DefKind::Map,
            CompletionItemKind::STRUCT,
            "replacement map",
        ),
        ("mutv", _) => names(
            |k| k == DefKind::Variable { mutable: true },
            CompletionItemKind::VARIABLE,
            "mutable variable",
        ),
        ("unorm", _) => [
            ("nfc", "Canonical composition (é as one character)."),
            ("nfd", "Canonical decomposition (e + combining accent)."),
            (
                "nfkc",
                "Compatibility composition (also folds ligatures, full-width forms…).",
            ),
            ("nfkd", "Compatibility decomposition."),
        ]
        .iter()
        .map(|(m, d)| {
            simple(
                m,
                CompletionItemKind::ENUM_MEMBER,
                "Unicode normalization form".into(),
                Some(d.to_string()),
            )
        })
        .collect(),
        (_, "file" | "pipeline") => {
            path_completion(path, typed, cur, enc, line_no, instr.mnemonic == "ppjn")
        }
        _ => vec![],
    }
}

fn template_completion(
    doc: &Document,
    cur: &Cursor,
    typed: &str,
    enc: Encoding,
    line_no: usize,
) -> Option<Vec<CompletionItem>> {
    if !cur.in_word {
        return None;
    }
    let open_var = typed.rfind("{{").filter(|&i| !typed[i..].contains("}}"));
    let open_expr = typed.rfind("[[").filter(|&i| !typed[i..].contains("]]"));
    let (start, closing) = match (open_var, open_expr) {
        (Some(v), e) if e.is_none_or(|e| v > e) => {
            let after = &cur.line[cur.offset..];
            (
                cur.word_start + v + 2,
                if after.starts_with("}}") { "" } else { "}}" },
            )
        }
        (_, Some(e)) => {
            // Replace only the identifier being typed inside the expression.
            let inner = &typed[e + 2..];
            let ident_len = inner
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .map(char::len_utf8)
                .sum::<usize>();
            (cur.offset - ident_len, "")
        }
        _ => return None,
    };
    let start = start.min(cur.offset);
    let range = enc.range(line_no, cur.line, start, cur.offset);
    let mut items: Vec<CompletionItem> = doc
        .names(|k| matches!(k, DefKind::Variable { .. }))
        .into_iter()
        .map(|d| CompletionItem {
            label: d.name.clone(),
            kind: Some(CompletionItemKind::VARIABLE),
            detail: Some(format!("variable (line {})", d.line + 1)),
            documentation: Some(markdown(format!("```textforge\n{}\n```", d.source))),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                range,
                new_text: format!("{}{closing}", d.name),
            })),
            ..Default::default()
        })
        .collect();
    items.extend(BUILTINS.iter().map(|(name, desc)| CompletionItem {
        label: name.to_string(),
        kind: Some(CompletionItemKind::CONSTANT),
        detail: Some("built-in (read-only)".into()),
        documentation: Some(markdown(desc.to_string())),
        sort_text: Some(format!("~{name}")),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit {
            range,
            new_text: format!("{name}{closing}"),
        })),
        ..Default::default()
    }));
    Some(items)
}

fn path_completion(
    doc_path: Option<&Path>,
    typed: &str,
    cur: &Cursor,
    enc: Encoding,
    line_no: usize,
    pipelines_only: bool,
) -> Vec<CompletionItem> {
    let Some(base) = doc_path.and_then(Path::parent) else {
        return vec![];
    };
    let written = typed.trim_start_matches(['\'', '"']);
    let quote_len = typed.len() - written.len();
    let split = written.rfind(['/', '\\']).map(|i| i + 1).unwrap_or(0);
    let (dir_part, _file_part) = written.split_at(split);
    let dir = if Path::new(dir_part).is_absolute() {
        Path::new(dir_part).to_path_buf()
    } else {
        base.join(dir_part)
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return vec![];
    };
    let start = cur.word_start + quote_len + split;
    let range = enc.range(line_no, cur.line, start, cur.offset);
    let mut items: Vec<CompletionItem> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_dir = e.file_type().ok()?.is_dir();
            if name.starts_with('.') && !written[split..].starts_with('.') {
                return None;
            }
            if pipelines_only && !is_dir {
                let ext = Path::new(&name).extension()?.to_str()?;
                if !matches!(ext, "textforge" | "tft" | "textforgebc" | "tfb") {
                    return None;
                }
            }
            let label = if is_dir {
                format!("{name}/")
            } else {
                name.clone()
            };
            Some(CompletionItem {
                label: label.clone(),
                kind: Some(if is_dir {
                    CompletionItemKind::FOLDER
                } else {
                    CompletionItemKind::FILE
                }),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                    range,
                    new_text: label,
                })),
                command: is_dir
                    .then(|| Command::new("".into(), "editor.action.triggerSuggest".into(), None)),
                ..Default::default()
            })
        })
        .collect();
    items.sort_by(|a, b| a.label.cmp(&b.label));
    items
}

// --------------------------------------------------------------------- hover

pub fn hover(doc: &Document, pos: Position, enc: Encoding) -> Option<Hover> {
    let line_no = pos.line as usize;
    let line = doc.lines.get(line_no)?;
    let offset = enc.offset(line, pos.character);
    let lexed = &doc.lexed[line_no];
    if lexed.kind != LineKind::Instruction || lexed.comment.is_some_and(|c| offset >= c) {
        return None;
    }
    let hover = |md: String, s: usize, e: usize| {
        Some(Hover {
            contents: HoverContents::Markup(markup(md)),
            range: Some(enc.range(line_no, line, s, e)),
        })
    };

    // The `;` that ends the line.
    if let Some(semi) = lexed.semicolon
        && (offset == semi || (offset == semi + 1 && lexed.word_at(offset).is_none()))
    {
        let outer = lexed.words.first().and_then(|w| CATALOG.get(&w.value))?;
        return hover(
            format!("`;` ends the instruction.\n\n---\n\n{}", outer.markdown()),
            semi,
            semi + 1,
        );
    }

    let index = lexed
        .words
        .iter()
        .position(|w| w.start <= offset && offset < w.end.max(w.start + 1))?;
    let word = &lexed.words[index];
    let raw = &line[word.start..word.end];
    let rel = offset - word.start;

    match slot_at(&lexed.words, index) {
        Slot::Mnemonic { parent } => {
            let Some(instr) = CATALOG.get(&word.value) else {
                return hover(unknown_markdown(&word.value), word.start, word.end);
            };
            let mut md = String::new();
            if let Some((p, i)) = parent {
                md.push_str(&format!(
                    "Nested instruction: the `{{{}}}` parameter of `{}`.\n\n```textforge\n{}\n```\n\n---\n\n",
                    p.params[i].name, p.mnemonic, p.syntax
                ));
            }
            md.push_str(&instr.markdown());
            hover(md, word.start, word.end)
        }
        Slot::Param { instr, index: pi } => {
            let p = &instr.params[pi];
            if let ParamKind::Keyword(k) = p.kind {
                let md = format!(
                    "**`{k}`** — keyword of `{}`. {}\n\n---\n\n{}",
                    instr.mnemonic,
                    keyword_doc(k).unwrap_or(""),
                    instr.markdown()
                );
                return hover(md, word.start, word.end);
            }

            // The most specific element under the cursor: a variable, a
            // function or operator of an expression, then the parameter.
            let whole_expression = instr.mnemonic == "eval" && pi == 0;
            let (inner, (s, e)) = match element_at(doc, raw, rel, whole_expression) {
                Some((md, s, e)) => (Some(md), (word.start + s, word.start + e)),
                None => (None, (word.start, word.end)),
            };
            let mut md = String::new();
            if let Some(inner) = inner {
                md.push_str(&inner);
                md.push_str("\n\n---\n\n");
            }
            md.push_str(&param_markdown(doc, line_no, instr, pi, word));
            md.push_str("\n\n---\n\n");
            md.push_str(&instr.markdown());
            hover(md, s, e)
        }
        Slot::Extra { instr } => hover(
            format!(
                "⚠️ Extra argument: `{}` takes {} parameter(s), so TextForge rejects this line.\n\n---\n\n{}",
                instr.mnemonic,
                instr
                    .params
                    .iter()
                    .filter(|p| !matches!(p.kind, ParamKind::Keyword(_)))
                    .count(),
                instr.markdown()
            ),
            word.start,
            word.end,
        ),
        Slot::Unknown => None,
    }
}

/// Explains the variable read, or the expression token, at byte `rel` of a
/// raw word. Returns the Markdown and the element's range in the word.
fn element_at(
    doc: &Document,
    raw: &str,
    rel: usize,
    whole_expression: bool,
) -> Option<(String, usize, usize)> {
    use crate::document::{PieceKind, pieces};
    let expression = |code: &str, base: usize, framed: bool| -> Option<(String, usize, usize)> {
        let tokens = crate::expr::tokenize(code);
        let token = tokens
            .iter()
            .find(|t| base + t.start <= rel && rel < base + t.end.max(t.start + 1));
        let about = if framed {
            "Expression `[[ … ]]`: evaluated when the instruction runs; its result replaces it in the parameter."
        } else {
            "Expression evaluated when `eval` runs; the result is stored in the variable after `in`."
        };
        let Some(t) = token else {
            return Some((
                format!("{about}\n\n```\n{}\n```", code.trim()),
                base,
                base + code.len(),
            ));
        };
        use crate::expr::ExprTokenKind as K;
        let md = match t.kind {
            K::Variable => name_markdown(doc, DefKind::Variable { mutable: true }, &t.text),
            K::Function => match crate::expr::function_doc(&t.text) {
                Some((sig, desc)) => {
                    format!("```\n{sig}\n```\nFunction of the expression language. {desc}")
                }
                None => format!(
                    "Unknown function `{}`: TextForge expressions use the `evalexpr` built-ins.",
                    t.text
                ),
            },
            K::Operator => format!("**`{}`** — {}", t.text, crate::expr::operator_doc(&t.text)),
            K::Number => format!("Number `{}`.", t.text),
            K::Text => format!("Text literal {}.", t.text),
            K::Boolean => format!("Boolean `{}`.", t.text),
            K::Paren => format!("{about}\n\n```\n{}\n```", code.trim()),
        };
        Some((
            format!("{md}\n\n*In the expression* `{}`", code.trim()),
            base + t.start,
            base + t.end,
        ))
    };
    if whole_expression {
        let code = raw.trim_matches(['\'', '"']);
        let base = raw.find(code).unwrap_or(0);
        return expression(code, base, false);
    }
    let piece = pieces(raw)
        .into_iter()
        .find(|p| p.start <= rel && rel < p.end)?;
    match piece.kind {
        PieceKind::Template { name, .. } => Some((
            format!(
                "`{{{{{name}}}}}` is replaced by the value of `{name}` when the instruction runs.\n\n{}",
                name_markdown(doc, DefKind::Variable { mutable: true }, &name)
            ),
            piece.start,
            piece.end,
        )),
        PieceKind::Expression {
            inner_start,
            inner_end,
        } => {
            if rel < inner_start || rel >= inner_end {
                let code = &raw[inner_start..inner_end];
                return Some((
                    format!(
                        "Expression `[[ … ]]`: evaluated when the instruction runs; its result replaces it in the parameter.\n\n```\n{}\n```",
                        code.trim()
                    ),
                    piece.start,
                    piece.end,
                ));
            }
            expression(&raw[inner_start..inner_end], inner_start, true)
        }
    }
}

/// What a parameter is: its type, what it means for this instruction, and
/// the value written.
fn param_markdown(
    doc: &Document,
    line_no: usize,
    instr: &Instruction,
    index: usize,
    word: &crate::lexer::Word,
) -> String {
    let p = &instr.params[index];
    let written: Vec<&crate::catalog::Param> = instr
        .params
        .iter()
        .filter(|q| !matches!(q.kind, ParamKind::Keyword(_)))
        .collect();
    let position = written
        .iter()
        .position(|q| std::ptr::eq(*q, p))
        .map(|i| i + 1)
        .unwrap_or(1);
    let (ty, meaning) = crate::catalog::param_meaning(instr, p);
    let mut md = format!(
        "**`{{{}}}`** — parameter {} of {} of `{}`\n\n**Type:** {}\n\n{}",
        p.name,
        position,
        written.len(),
        instr.mnemonic,
        ty,
        meaning
    );
    let line = &doc.lines[line_no];
    let raw = &line[word.start..word.end];
    let dynamic = raw.contains("{{") || raw.contains("[[");
    let value = word.value.replace('\n', "\\n").replace('\t', "\\t");
    if dynamic {
        md.push_str(&format!(
            "\n\n**Value:** `{value}`, computed when the instruction runs."
        ));
    } else if p.kind == ParamKind::Number {
        match word.value.parse::<usize>() {
            Ok(n) => md.push_str(&format!("\n\n**Value:** `{n}`")),
            Err(_) => md.push_str(&format!("\n\n⚠️ `{value}` is not a non-negative integer.")),
        }
    } else {
        md.push_str(&format!(
            "\n\n**Value:** `{value}`{}",
            if word.quoted { " (quotes removed)" } else { "" }
        ));
    }
    // Names: where else they are defined or used.
    let kind = match (instr.mnemonic.as_str(), p.name.as_str()) {
        ("var" | "val" | "mutv" | "eval", "name") => Some(DefKind::Variable { mutable: true }),
        ("blk" | "cblk", "name") => Some(DefKind::Block),
        ("rmapd" | "rmape", "map") => Some(DefKind::Map),
        _ => None,
    };
    if let Some(kind) = kind
        && !word.value.is_empty()
    {
        md.push_str("\n\n");
        md.push_str(&name_markdown(doc, kind, &word.value));
    }
    md
}

fn unknown_markdown(word: &str) -> String {
    let s = CATALOG.suggestions(word);
    if s.is_empty() {
        format!("Unknown instruction `{word}`.")
    } else {
        format!(
            "Unknown instruction `{word}`. Did you mean {}?",
            s.iter()
                .map(|m| format!("`{m}`"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn name_markdown(doc: &Document, kind: DefKind, name: &str) -> String {
    if matches!(kind, DefKind::Variable { .. })
        && let Some((_, desc)) = BUILTINS.iter().find(|(b, _)| *b == name)
    {
        return format!("**`{name}`** — built-in variable (read-only)\n\n{desc}");
    }
    let what = match kind {
        DefKind::Variable { .. } => "variable",
        DefKind::Block => "block",
        DefKind::Map => "replacement map",
    };
    let defs: Vec<_> = doc.definitions_of(kind, name).collect();
    if defs.is_empty() {
        return format!("**`{name}`** — {what}\n\n⚠️ Not defined in this pipeline.");
    }
    let mut md = format!("**`{name}`** — {what}");
    if let Some(d) = defs.first()
        && let DefKind::Variable { mutable } = d.kind
    {
        md.push_str(if mutable {
            " (mutable)"
        } else {
            " (immutable, `val`)"
        });
    }
    md.push_str("\n\n```textforge\n");
    for d in defs.iter().take(10) {
        md.push_str(&format!("{}  // line {}\n", d.source, d.line + 1));
    }
    if defs.len() > 10 {
        md.push_str(&format!("// … {} more\n", defs.len() - 10));
    }
    md.push_str("```");
    md
}

// ------------------------------------------------------------ signature help

pub fn signature_help(doc: &Document, pos: Position, enc: Encoding) -> Option<SignatureHelp> {
    let line_no = pos.line as usize;
    let line = doc.lines.get(line_no)?;
    let offset = enc.offset(line, pos.character);
    let cur = cursor(doc, line_no, offset)?;
    let (instr, active) = match slot_at(&cur.lexed.words, cur.index) {
        Slot::Param { instr, index } => (instr, Some(index)),
        Slot::Mnemonic {
            parent: Some((p, i)),
        } if !cur.in_word => (p, Some(i)),
        Slot::Mnemonic { .. } => (CATALOG.get(&cur.lexed.words.get(cur.index)?.value)?, None),
        Slot::Extra { instr } => (instr, None),
        Slot::Unknown => return None,
    };
    let parameters = instr
        .params
        .iter()
        .map(|p| ParameterInformation {
            label: ParameterLabel::LabelOffsets([p.label.0 as u32, p.label.1 as u32]),
            documentation: Some({
                let (ty, m) = crate::catalog::param_meaning(instr, p);
                Documentation::String(format!("{ty}: {m}"))
            }),
        })
        .collect();
    Some(SignatureHelp {
        signatures: vec![SignatureInformation {
            label: instr.syntax.clone(),
            documentation: Some(markdown(format!(
                "{}\n\n[docs.rs]({})",
                instr.summary, instr.url
            ))),
            parameters: Some(parameters),
            active_parameter: active.map(|a| a as u32),
        }],
        active_signature: Some(0),
        active_parameter: active.map(|a| a as u32),
    })
}

// --------------------------------------------------------------- diagnostics

pub fn diagnostics(doc: &Document, enc: Encoding) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (line_no, lexed) in doc.lexed.iter().enumerate() {
        if lexed.kind != LineKind::Instruction {
            continue;
        }
        let line = &doc.lines[line_no];
        let first = lexed.words.first().map(|w| w.start).unwrap_or(0);
        let end = lexed
            .semicolon
            .map(|s| s + 1)
            .unwrap_or_else(|| lexed.comment.unwrap_or(line.len()));
        let end = first.max(line[..end].trim_end().len());

        // Unknown instruction names: precise range and suggestions.
        if let Some((wi, _)) = chain(&lexed.words).into_iter().find(|(_, i)| i.is_none()) {
            let w = &lexed.words[wi];
            let suggestions = CATALOG.suggestions(&w.value);
            let mut message = format!("unknown instruction `{}`", w.value);
            if !suggestions.is_empty() {
                message.push_str(&format!(
                    "; did you mean {}?",
                    suggestions
                        .iter()
                        .map(|s| format!("`{s}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            out.push(Diagnostic {
                range: enc.range(line_no, line, w.start, w.end),
                severity: Some(DiagnosticSeverity::ERROR),
                code: Some(NumberOrString::String("unknown-instruction".into())),
                source: Some("textforge".into()),
                message,
                data: Some(json!({ "suggestions": suggestions })),
                ..Default::default()
            });
            continue;
        }

        // Everything else: ask the TextForge parser itself.
        let checked = textforge::text::reader::read_from_text(line).and_then(|w| static_check(&w));
        if let Err(e) = checked {
            let msg = e.error_code.message().to_string();
            let missing_semicolon = lexed.semicolon.is_none() && msg.contains(';');
            let (range, code) = if missing_semicolon {
                (
                    enc.range(line_no, line, end, end),
                    "missing-semicolon".to_string(),
                )
            } else {
                (
                    enc.range(line_no, line, first, end),
                    e.error_code.name().to_string(),
                )
            };
            let mut message = msg;
            if let Some(cause) = e.cause() {
                message.push_str(&format!(" ({cause})"));
            }
            out.push(Diagnostic {
                range,
                severity: Some(DiagnosticSeverity::ERROR),
                code: Some(NumberOrString::String(code)),
                source: Some("textforge".into()),
                message,
                ..Default::default()
            });
        }
    }

    // Names that are used but never defined.
    for r in &doc.references {
        let line = &doc.lines[r.line];
        let defined = doc.definitions_of(r.kind, &r.name).next().is_some();
        let (message, code) = match r.kind {
            DefKind::Variable { .. } if is_builtin(&r.name) || defined => {
                if doc.lexed[r.line]
                    .words
                    .first()
                    .is_some_and(|w| w.value == "mutv")
                    && doc.lexed[r.line]
                        .words
                        .get(1)
                        .is_some_and(|w| w.start == r.start)
                    && doc
                        .definitions_of(r.kind, &r.name)
                        .all(|d| d.kind == DefKind::Variable { mutable: false })
                {
                    (
                        format!(
                            "`{}` is immutable (defined with `val`); `mutv` will fail",
                            r.name
                        ),
                        "immutable-variable",
                    )
                } else {
                    continue;
                }
            }
            DefKind::Variable { .. } => (
                format!("variable `{}` is not defined in this pipeline", r.name),
                "undefined-variable",
            ),
            DefKind::Block if !defined => (
                format!("block `{}` is never defined with `blk`", r.name),
                "undefined-block",
            ),
            DefKind::Map if !defined => (
                format!("replacement map `{}` is never defined with `rmapd`", r.name),
                "undefined-map",
            ),
            _ => continue,
        };
        out.push(Diagnostic {
            range: enc.range(r.line, line, r.start, r.end),
            severity: Some(DiagnosticSeverity::WARNING),
            code: Some(NumberOrString::String(code.into())),
            source: Some("textforge".into()),
            message,
            ..Default::default()
        });
    }
    out
}

/// Binds literal parameters the way a run would, so errors that TextForge
/// only reports when the pipeline is loaded (an invalid regex, an unknown
/// Unicode form, a reversed range…) show up while typing. Parameters that
/// depend on variables or files are left to run time.
fn static_check(w: &TokenWrapper) -> Result<(), textforge::utils::errors::TextForgeError> {
    const FILE_INSTRUCTIONS: [&str; 5] = ["wtf", "apf", "ppf", "inf", "ppjn"];
    let mut literals = Vec::new();
    let mut checkable = !FILE_INSTRUCTIONS.contains(&w.token.get_string_repr());
    for p in w.get_params() {
        match p {
            ValType::Literal(TextForgeParamTypes::Token(inner)) => {
                static_check(inner)?;
                checkable = false;
            }
            ValType::Literal(TextForgeParamTypes::String(s))
                if s.contains("{{") || s.contains("[[") =>
            {
                checkable = false
            }
            ValType::Literal(TextForgeParamTypes::Pipeline(_) | TextForgeParamTypes::VarRef(_))
            | ValType::VarRef(_) => checkable = false,
            ValType::Literal(lit) => literals.push(lit.clone()),
        }
    }
    if checkable {
        w.get_default_token().set_params(&literals)?;
    }
    Ok(())
}

// -------------------------------------------------------------- code actions

pub fn code_actions(uri: &Uri, diagnostics: &[Diagnostic]) -> Vec<CodeActionOrCommand> {
    let mut out = Vec::new();
    for d in diagnostics {
        let Some(NumberOrString::String(code)) = &d.code else {
            continue;
        };
        let edit = |title: String, range: Range, text: String, preferred: bool| {
            CodeActionOrCommand::CodeAction(CodeAction {
                title,
                kind: Some(CodeActionKind::QUICKFIX),
                diagnostics: Some(vec![d.clone()]),
                edit: Some(WorkspaceEdit {
                    changes: Some(
                        [(
                            uri.clone(),
                            vec![TextEdit {
                                range,
                                new_text: text,
                            }],
                        )]
                        .into_iter()
                        .collect(),
                    ),
                    ..Default::default()
                }),
                is_preferred: Some(preferred),
                ..Default::default()
            })
        };
        match code.as_str() {
            "unknown-instruction" => {
                let suggestions = d
                    .data
                    .as_ref()
                    .and_then(|v| v["suggestions"].as_array().cloned())
                    .unwrap_or_default();
                for (n, s) in suggestions.iter().filter_map(|s| s.as_str()).enumerate() {
                    out.push(edit(
                        format!("Replace with `{s}`"),
                        d.range,
                        s.to_string(),
                        n == 0,
                    ));
                }
            }
            "missing-semicolon" => out.push(edit("Add `;`".into(), d.range, ";".into(), true)),
            "undefined-variable" => {
                // Declare it at the top of the pipeline.
                let start = Position::new(0, 0);
                let var = d.message.split('`').nth(1).unwrap_or_default();
                if !var.is_empty() {
                    out.push(edit(
                        format!("Declare `var {var} = '';` at the top"),
                        Range::new(start, start),
                        format!("var {var} = '';\n"),
                        false,
                    ));
                }
            }
            _ => {}
        }
    }
    out
}

// ----------------------------------------------------------- semantic tokens

pub const TOKEN_TYPES: &[SemanticTokenType] = &[
    SemanticTokenType::KEYWORD,
    SemanticTokenType::FUNCTION,
    SemanticTokenType::STRING,
    SemanticTokenType::NUMBER,
    SemanticTokenType::VARIABLE,
    SemanticTokenType::COMMENT,
    SemanticTokenType::OPERATOR,
    SemanticTokenType::MACRO,
];
pub const TOKEN_MODIFIERS: &[SemanticTokenModifier] = &[
    SemanticTokenModifier::DECLARATION,
    SemanticTokenModifier::READONLY,
    SemanticTokenModifier::DEFAULT_LIBRARY,
];

const T_KEYWORD: u32 = 0;
const T_FUNCTION: u32 = 1;
const T_STRING: u32 = 2;
const T_NUMBER: u32 = 3;
const T_VARIABLE: u32 = 4;
const T_COMMENT: u32 = 5;
const T_OPERATOR: u32 = 6;
const T_MACRO: u32 = 7;
const M_DECLARATION: u32 = 1;
const M_READONLY: u32 = 2;
const M_DEFAULT_LIBRARY: u32 = 4;

pub fn semantic_tokens(doc: &Document, enc: Encoding) -> Vec<SemanticToken> {
    // (line, start byte, end byte, type, modifiers)
    let mut spans: Vec<(usize, usize, usize, u32, u32)> = Vec::new();
    for (line_no, lexed) in doc.lexed.iter().enumerate() {
        let line = &doc.lines[line_no];
        match lexed.kind {
            LineKind::Blank => continue,
            LineKind::Comment => {
                let c = lexed.comment.unwrap_or(0);
                spans.push((line_no, c, line.trim_end().len(), T_COMMENT, 0));
                continue;
            }
            LineKind::Instruction => {}
        }
        for (wi, w) in lexed.words.iter().enumerate() {
            match slot_at(&lexed.words, wi) {
                Slot::Mnemonic { .. } => {
                    if let Some(i) = CATALOG.get(&w.value) {
                        let t = if i.is_transform() {
                            T_FUNCTION
                        } else {
                            T_KEYWORD
                        };
                        spans.push((line_no, w.start, w.end, t, M_DEFAULT_LIBRARY));
                    }
                }
                Slot::Param { instr, index } => {
                    let p = &instr.params[index];
                    let defines = matches!(
                        (instr.mnemonic.as_str(), index),
                        ("var" | "val" | "blk" | "rmapd", 0) | ("eval", 2)
                    );
                    match p.kind {
                        ParamKind::Keyword("=") => {
                            spans.push((line_no, w.start, w.end, T_OPERATOR, 0))
                        }
                        ParamKind::Keyword(_) => {
                            spans.push((line_no, w.start, w.end, T_KEYWORD, 0))
                        }
                        _ if defines => {
                            let m = M_DECLARATION
                                | if instr.mnemonic == "val" {
                                    M_READONLY
                                } else {
                                    0
                                };
                            spans.push((line_no, w.start, w.end, T_VARIABLE, m));
                        }
                        _ if matches!(instr.mnemonic.as_str(), "mutv" | "cblk" | "rmape")
                            && index == 0 =>
                        {
                            spans.push((line_no, w.start, w.end, T_VARIABLE, 0))
                        }
                        ParamKind::Number => {
                            push_templated(&mut spans, line_no, line, w.start, w.end, T_NUMBER)
                        }
                        _ => push_templated(&mut spans, line_no, line, w.start, w.end, T_STRING),
                    }
                }
                _ => {}
            }
        }
        if let Some(s) = lexed.semicolon {
            spans.push((line_no, s, s + 1, T_OPERATOR, 0));
        }
        if let Some(c) = lexed.comment {
            spans.push((line_no, c, line.trim_end().len(), T_COMMENT, 0));
        }
    }
    spans.sort_by_key(|s| (s.0, s.1));

    let mut out = Vec::with_capacity(spans.len());
    let (mut prev_line, mut prev_col) = (0u32, 0u32);
    for (line_no, s, e, t, m) in spans {
        if e <= s {
            continue;
        }
        let line = &doc.lines[line_no];
        let col = enc.column(line, s);
        let len = enc.column(line, e) - col;
        let l = line_no as u32;
        let delta_start = if l == prev_line { col - prev_col } else { col };
        out.push(SemanticToken {
            delta_line: l - prev_line,
            delta_start,
            length: len,
            token_type: t,
            token_modifiers_bitset: m,
        });
        prev_line = l;
        prev_col = col;
    }
    out
}

/// Splits a word into `{{var}}` / `[[expr]]` pieces and the rest.
fn push_templated(
    spans: &mut Vec<(usize, usize, usize, u32, u32)>,
    line_no: usize,
    line: &str,
    start: usize,
    end: usize,
    base: u32,
) {
    let raw = &line[start..end];
    let mut pos = 0;
    let mut i = 0;
    while i < raw.len() {
        let (open, close, t) = if raw.as_bytes()[i..].starts_with(b"{{") {
            ("{{", "}}", T_VARIABLE)
        } else if raw.as_bytes()[i..].starts_with(b"[[") {
            ("[[", "]]", T_MACRO)
        } else {
            i += raw[i..].chars().next().map(char::len_utf8).unwrap_or(1);
            continue;
        };
        let Some(c) = raw[i + open.len()..].find(close) else {
            break;
        };
        let stop = i + open.len() + c + close.len();
        if i > pos {
            spans.push((line_no, start + pos, start + i, base, 0));
        }
        spans.push((line_no, start + i, start + stop, t, 0));
        pos = stop;
        i = stop;
    }
    if pos < raw.len() {
        spans.push((line_no, start + pos, end, base, 0));
    }
}

// -------------------------------------------------- symbols, names, formatting

#[allow(deprecated)]
pub fn document_symbols(doc: &Document, enc: Encoding) -> Vec<DocumentSymbol> {
    doc.names(|_| true)
        .into_iter()
        .map(|d| {
            let line = &doc.lines[d.line];
            let (kind, detail) = match d.kind {
                DefKind::Variable { mutable: true } => (SymbolKind::VARIABLE, "var"),
                DefKind::Variable { mutable: false } => (SymbolKind::CONSTANT, "val"),
                DefKind::Block => (SymbolKind::FUNCTION, "block"),
                DefKind::Map => (SymbolKind::STRUCT, "replacement map"),
            };
            DocumentSymbol {
                name: d.name.clone(),
                detail: Some(detail.into()),
                kind,
                tags: None,
                deprecated: None,
                range: enc.range(d.line, line, 0, line.trim_end().len()),
                selection_range: enc.range(d.line, line, d.start, d.end),
                children: None,
            }
        })
        .collect()
}

/// Every occurrence (definitions and uses) of the name under the cursor.
pub fn occurrences(
    doc: &Document,
    pos: Position,
    enc: Encoding,
    include_defs: bool,
    include_refs: bool,
) -> Option<(String, Vec<Range>)> {
    let line_no = pos.line as usize;
    let line = doc.lines.get(line_no)?;
    let (kind, name, ..) = doc.name_at(line_no, enc.offset(line, pos.character))?;
    let mut ranges = Vec::new();
    if include_defs {
        ranges.extend(
            doc.definitions_of(kind, &name)
                .map(|d| enc.range(d.line, &doc.lines[d.line], d.start, d.end)),
        );
    }
    if include_refs {
        ranges.extend(
            doc.references
                .iter()
                .filter(|r| same_kind(r.kind, kind) && r.name == name)
                .map(|r| enc.range(r.line, &doc.lines[r.line], r.start, r.end)),
        );
    }
    Some((name, ranges))
}

/// Normalizes spacing: one space between words, `;` right after the last
/// word, trailing whitespace removed. Lines that do not lex cleanly are only
/// right-trimmed. Indentation is kept.
pub fn format(doc: &Document, enc: Encoding) -> Vec<TextEdit> {
    let mut edits = Vec::new();
    for (line_no, lexed) in doc.lexed.iter().enumerate() {
        let line = &doc.lines[line_no];
        let formatted = match lexed.kind {
            LineKind::Blank => String::new(),
            LineKind::Comment => line.trim_end().to_string(),
            LineKind::Instruction => {
                let clean = lexed.semicolon.is_some()
                    && !lexed.words.is_empty()
                    && lexed.words.iter().all(|w| !w.unterminated);
                if clean {
                    let indent = &line[..lexed.words[0].start];
                    let words: Vec<&str> =
                        lexed.words.iter().map(|w| &line[w.start..w.end]).collect();
                    let mut s = format!("{indent}{};", words.join(" "));
                    if let Some(c) = lexed.comment {
                        s.push(' ');
                        s.push_str(line[c..].trim_end());
                    }
                    s
                } else {
                    line.trim_end().to_string()
                }
            }
        };
        if formatted != *line {
            edits.push(TextEdit {
                range: enc.range(line_no, line, 0, line.len()),
                new_text: formatted,
            });
        }
    }
    edits
}

fn markdown(value: String) -> Documentation {
    Documentation::MarkupContent(markup(value))
}

fn markup(value: String) -> MarkupContent {
    MarkupContent {
        kind: MarkupKind::Markdown,
        value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(s: &str) -> Document {
        Document::new(s.to_string())
    }
    fn caps() -> ClientCaps {
        ClientCaps {
            encoding: Encoding::Utf8,
            snippets: true,
        }
    }
    fn labels(items: &[CompletionItem]) -> Vec<&str> {
        items.iter().map(|i| i.label.as_str()).collect()
    }

    #[test]
    fn completes_instructions_with_snippets() {
        let d = doc("rn");
        let items = completion(&d, None, Position::new(0, 2), caps());
        let rnw = items.iter().find(|i| i.label == "rnw").unwrap();
        match &rnw.text_edit {
            Some(CompletionTextEdit::Edit(e)) => {
                assert_eq!(e.new_text, "rnw ${1:pattern} ${2:text} ${3:n};$0");
                assert_eq!(
                    e.range,
                    Range::new(Position::new(0, 0), Position::new(0, 2))
                );
            }
            other => panic!("{other:?}"),
        }
        assert!(items.len() >= 80);
    }

    #[test]
    fn completes_nested_instructions_and_keywords() {
        let d = doc("ifdc x ");
        assert_eq!(
            labels(&completion(&d, None, Position::new(0, 7), caps())),
            ["do"]
        );
        let d = doc("ifdc x do ");
        assert!(labels(&completion(&d, None, Position::new(0, 10), caps())).contains(&"tua"));
        let d = doc("iter 3 times ;");
        let items = completion(&d, None, Position::new(0, 13), caps());
        let ate = items.iter().find(|i| i.label == "ate").unwrap();
        // A `;` already follows: no snippet (rest of line is just `;`), so no double `;`.
        match &ate.text_edit {
            Some(CompletionTextEdit::Edit(e)) => assert!(!e.new_text.ends_with(";;")),
            _ => panic!(),
        }
    }

    #[test]
    fn completes_names() {
        let d = doc("blk tidy assoc tbs;\nvar who = x;\ncblk \nate '{{w");
        assert_eq!(
            labels(&completion(&d, None, Position::new(2, 5), caps())),
            ["tidy"]
        );
        let items = completion(&d, None, Position::new(3, 8), caps());
        assert!(labels(&items).contains(&"who"));
        assert!(labels(&items).contains(&"__LINES__"));
        let d = doc("unorm ");
        assert_eq!(
            labels(&completion(&d, None, Position::new(0, 6), caps())),
            ["nfc", "nfd", "nfkc", "nfkd"]
        );
    }

    #[test]
    fn hovers_and_signatures() {
        let d = doc("rnw a b 2;\nvar x = 1;\nate {{x}};");
        let h = hover(&d, Position::new(0, 1), Encoding::Utf8).unwrap();
        let HoverContents::Markup(m) = h.contents else {
            panic!()
        };
        assert!(m.value.contains("rnw {pattern} {text} {n};"));
        let h = hover(&d, Position::new(2, 6), Encoding::Utf8).unwrap();
        let HoverContents::Markup(m) = h.contents else {
            panic!()
        };
        assert!(m.value.contains("var x = 1;"), "{}", m.value);

        let s = signature_help(&d, Position::new(0, 6), Encoding::Utf8).unwrap();
        assert_eq!(s.active_parameter, Some(1));
    }

    #[test]
    fn reports_parser_errors_and_unknown_names() {
        let d = doc(
            "tuaa;\ntua\nrnw a b notanumber;\ncblk nope;\nate {{missing}};\nval k = 1;\nmutv k = 2;\n// fine\ntua; // fine\n",
        );
        let diags = diagnostics(&d, Encoding::Utf8);
        let codes: Vec<_> = diags
            .iter()
            .map(|d| match &d.code {
                Some(NumberOrString::String(s)) => (d.range.start.line, s.as_str()),
                _ => panic!(),
            })
            .collect();
        assert!(codes.contains(&(0, "unknown-instruction")), "{codes:?}");
        assert!(codes.contains(&(1, "missing-semicolon")), "{codes:?}");
        assert!(codes.iter().any(|c| c.0 == 2), "{codes:?}");
        assert!(codes.contains(&(3, "undefined-block")), "{codes:?}");
        assert!(codes.contains(&(4, "undefined-variable")), "{codes:?}");
        assert!(codes.contains(&(6, "immutable-variable")), "{codes:?}");
        assert!(!codes.iter().any(|c| c.0 >= 7), "{codes:?}");
    }

    #[test]
    fn semantic_tokens_are_ordered() {
        let d = doc("// c\nvar x = 1;\nate 'a{{x}}b' ; # c\n");
        let toks = semantic_tokens(&d, Encoding::Utf16);
        assert!(toks.len() >= 8);
    }

    fn hover_text(d: &Document, line: u32, col: u32) -> String {
        match hover(d, Position::new(line, col), Encoding::Utf8).map(|h| h.contents) {
            Some(HoverContents::Markup(m)) => m.value,
            _ => String::new(),
        }
    }

    #[test]
    fn hover_explains_every_point() {
        let d = doc(
            "blk tidy assoc tbs;\nrnw 'a+' '$1' [[len(who) + 1]];\nvar who = x;\neval 'who + 2' in n;\nifdc x do tua;\nate {{who}};",
        );
        // The instruction name and its keyword both show the instruction.
        let blk = hover_text(&d, 0, 1);
        assert!(blk.contains("blk {name} assoc {instruction};"), "{blk}");
        let assoc = hover_text(&d, 0, 10);
        assert!(
            assoc.contains("keyword of `blk`") && assoc.contains(&blk),
            "{assoc}"
        );
        // A parameter shows its type, then the instruction.
        let name = hover_text(&d, 0, 5);
        assert!(
            name.contains("**Type:** block name") && name.contains("blk {name}"),
            "{name}"
        );
        let pattern = hover_text(&d, 1, 5);
        assert!(
            pattern.contains("**Type:** regular expression"),
            "{pattern}"
        );
        assert!(hover_text(&d, 1, 9).contains("replacement template"));
        // Inside an expression: function, variable, operator.
        let f = hover_text(&d, 1, 16);
        assert!(
            f.contains("len(value)") && f.contains("**Type:** number"),
            "{f}"
        );
        assert!(hover_text(&d, 1, 20).contains("var who = x;"));
        assert!(hover_text(&d, 1, 25).contains("Addition"));
        // eval's first parameter is an expression.
        assert!(hover_text(&d, 3, 6).contains("var who = x;"));
        assert!(hover_text(&d, 3, 10).contains("Addition"));
        // A nested instruction says where it sits.
        assert!(hover_text(&d, 4, 11).contains("Nested instruction"));
        // `{{who}}` and `;`.
        assert!(hover_text(&d, 5, 6).contains("replaced by the value of `who`"));
        assert!(hover_text(&d, 5, 11).contains("ends the instruction"));
    }

    /// Every feature at every position of awkward documents must not panic.
    #[test]
    fn never_panics() {
        let samples = [
            "var wörld = 'é👩🏽‍💻';\nate '{{wörld}} [[ len(\"é\") + 1 ]]';\n",
            "ifdc 'a' do iter [[1+ times onln {{ apply\n\u{feff}tua\n'unterminated\n\"x\\",
            "  ;\n#\n//\nrnw 'a b' \"c\\nd\" [[__COUNTER__]];   # c\nblk  assoc ;\nppjn ../x.textforge;\n",
            "ate a;b; // c\r\nonck 0 1 apply rmapd m add 'x' 'ÿ';\r\n",
        ];
        for text in samples {
            let d = doc(text);
            for enc in [Encoding::Utf8, Encoding::Utf16] {
                let c = ClientCaps {
                    encoding: enc,
                    snippets: true,
                };
                diagnostics(&d, enc);
                semantic_tokens(&d, enc);
                format(&d, enc);
                document_symbols(&d, enc);
                for (l, line) in d.lines.iter().enumerate() {
                    for col in 0..=(line.len() as u32 + 2) {
                        let p = Position::new(l as u32, col);
                        completion(&d, Some(Path::new("/tmp/x.textforge")), p, c);
                        hover(&d, p, enc);
                        signature_help(&d, p, enc);
                        occurrences(&d, p, enc, true, true);
                    }
                }
            }
        }
    }

    #[test]
    fn formats_spacing() {
        let d = doc("  ate    'a  b'   ;   \nrnw a  b 1;  // x\n");
        let edits = format(&d, Encoding::Utf8);
        let texts: Vec<_> = edits.iter().map(|e| e.new_text.as_str()).collect();
        assert_eq!(texts, ["  ate 'a  b';", "rnw a b 1; // x"]);
    }
}
