//! Regenerates `data/instructions.json` from the sources of the `textforge`
//! crate this project depends on.
//!
//! The documentation the language server shows (summary, syntax, category and
//! the full description of every instruction) is the rustdoc that TextForge
//! itself ships, so it never drifts from the crate. Run this after bumping the
//! `textforge` dependency:
//!
//! ```text
//! cargo run --example gen_docs
//! ```
//!
//! It locates the crate with `cargo metadata`, so it works offline on any OS
//! once the dependency has been fetched.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use serde_json::{Value, json};

fn main() {
    let (version, root) = locate_textforge();
    let src = root.join("src");
    eprintln!("textforge {version} at {}", root.display());

    let index = parse_index(&fs::read_to_string(src.join("tokens/mod.rs")).expect("tokens/mod.rs"));

    let mut out = Vec::new();
    for kind in ["transforms", "instructions"] {
        let dir = src.join("tokens").join(kind);
        let mut names: Vec<String> = fs::read_dir(&dir)
            .expect("tokens dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for mnemonic in names {
            let file = dir.join(&mnemonic).join("mod.rs");
            let source = fs::read_to_string(&file).unwrap_or_default();
            let doc = struct_doc(&source, &mnemonic).unwrap_or_else(|| {
                panic!(
                    "no documentation found for `{mnemonic}` in {}",
                    file.display()
                )
            });
            let (head, body) = split_head(&doc);
            let entry = index.get(&mnemonic);
            let syntax = entry
                .map(|e| e.syntax.clone())
                .or_else(|| head.as_ref().map(|h| h.0.clone()))
                .unwrap_or_else(|| format!("{mnemonic};"));
            let summary = entry
                .map(|e| e.summary.clone())
                .or_else(|| head.as_ref().map(|h| h.1.clone()))
                .unwrap_or_default();
            let category = entry.map(|e| e.category.clone()).unwrap_or_else(|| {
                if kind == "transforms" {
                    "Transforms".into()
                } else {
                    "Control flow".into()
                }
            });
            let docs = rustdoc_to_markdown(&body, &version);
            out.push(json!({
                "mnemonic": mnemonic,
                "kind": if kind == "transforms" { "transform" } else { "instruction" },
                "category": category,
                "syntax": syntax,
                "summary": summary,
                "docs": docs,
                "url": format!("https://docs.rs/textforge/{version}/textforge/tokens/{kind}/{mnemonic}/struct.{}.html", struct_name(&mnemonic)),
            }));
        }
    }

    let data = json!({ "textforge_version": version, "instructions": out });
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/instructions.json");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, serde_json::to_string_pretty(&data).unwrap() + "\n").unwrap();
    eprintln!(
        "wrote {} instructions to {}",
        data["instructions"].as_array().unwrap().len(),
        target.display()
    );
}

/// Finds the `textforge` package this project resolves to.
fn locate_textforge() -> (String, PathBuf) {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let output = Command::new(cargo)
        .args(["metadata", "--format-version", "1"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("failed to run cargo metadata");
    assert!(output.status.success(), "cargo metadata failed");
    let meta: Value = serde_json::from_slice(&output.stdout).unwrap();
    let pkg = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "textforge")
        .expect("textforge is not a dependency");
    let manifest = PathBuf::from(pkg["manifest_path"].as_str().unwrap());
    (
        pkg["version"].as_str().unwrap().to_string(),
        manifest.parent().unwrap().to_path_buf(),
    )
}

struct IndexEntry {
    category: String,
    syntax: String,
    summary: String,
}

/// Parses the instruction index tables of `tokens/mod.rs`.
fn parse_index(source: &str) -> BTreeMap<String, IndexEntry> {
    let mut map = BTreeMap::new();
    let mut category = String::new();
    for line in source.lines() {
        let Some(line) = line.strip_prefix("//!") else {
            continue;
        };
        let line = line.trim();
        if let Some(h) = line.strip_prefix("### ") {
            category = h.trim().to_string();
            continue;
        }
        if !line.starts_with("| [`") {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split(" | ").map(str::trim).collect();
        if cells.len() < 3 {
            continue;
        }
        let Some(mnemonic) = cells[0]
            .strip_prefix("[`")
            .and_then(|c| c.split('`').next())
        else {
            continue;
        };
        map.insert(
            mnemonic.to_string(),
            IndexEntry {
                category: category.clone(),
                syntax: cells[1].trim_matches('`').to_string(),
                summary: cells[2..].join(" | "),
            },
        );
    }
    map
}

/// The `///` block that documents the instruction struct: the one whose
/// first line is `` `mnemonic ...` ``.
fn struct_doc(source: &str, mnemonic: &str) -> Option<Vec<String>> {
    let lines: Vec<&str> = source.lines().collect();
    let start = lines.iter().position(|l| {
        let t = l.trim_start();
        t.starts_with(&format!("/// `{mnemonic} ")) || t.starts_with(&format!("/// `{mnemonic};"))
    })?;
    let mut doc = Vec::new();
    for l in &lines[start..] {
        let t = l.trim_start();
        if let Some(rest) = t.strip_prefix("///") {
            doc.push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
        } else {
            break;
        }
    }
    Some(doc)
}

/// Splits the first line (`` `syntax` — summary ``) from the rest.
fn split_head(doc: &[String]) -> (Option<(String, String)>, Vec<String>) {
    let first = doc.first().cloned().unwrap_or_default();
    let head = first
        .split_once(" — ")
        .map(|(s, d)| (s.trim_matches('`').to_string(), d.trim().to_string()));
    (head, doc.iter().skip(1).cloned().collect())
}

fn struct_name(mnemonic: &str) -> String {
    let mut c = mnemonic.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// Turns rustdoc into plain Markdown for editors: hidden doctest lines are
/// dropped, bare fences become `rust`, and intra-doc links point to docs.rs.
fn rustdoc_to_markdown(body: &[String], version: &str) -> String {
    let mut out = Vec::new();
    let mut in_code = false;
    for line in body {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            if !in_code {
                in_code = true;
                let lang = trimmed.trim_start_matches('`').trim();
                let lang = if lang.is_empty()
                    || lang.contains("rust")
                    || lang == "no_run"
                    || lang == "ignore"
                {
                    "rust"
                } else {
                    lang
                };
                out.push(format!("```{lang}"));
            } else {
                in_code = false;
                out.push("```".into());
            }
            continue;
        }
        if in_code {
            if trimmed == "#" || trimmed.starts_with("# ") {
                continue;
            }
            out.push(line.clone());
        } else if trimmed.starts_with('#') {
            // Hovers are small: demote headings so `# Example` is not a title.
            let level = trimmed.chars().take_while(|&c| c == '#').count();
            let text = trimmed[level..].trim().trim_end_matches(':');
            let text = if text == "Example" || text == "Examples" {
                "Example (Rust API)"
            } else {
                text
            };
            out.push(format!(
                "{} {}",
                "#".repeat((level + 3).min(6)),
                rewrite_links(text, version)
            ));
        } else {
            out.push(rewrite_links(line, version));
        }
    }
    // Trim leading/trailing blank lines.
    while out.first().is_some_and(|l| l.trim().is_empty()) {
        out.remove(0);
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    out.join("\n")
}

fn rewrite_links(line: &str, version: &str) -> String {
    let mut result = String::new();
    let mut rest = line;
    while let Some(pos) = rest.find("](") {
        let (before, after) = rest.split_at(pos + 2);
        result.push_str(before);
        let end = after.find(')').unwrap_or(after.len());
        let target = &after[..end];
        result.push_str(&doc_url(target, version));
        rest = &after[end..];
    }
    result.push_str(rest);
    result
}

fn doc_url(target: &str, version: &str) -> String {
    if target.starts_with("http") || target.starts_with('#') {
        return target.to_string();
    }
    let path = target
        .trim_start_matches("crate::")
        .trim_start_matches("self::")
        .trim_start_matches("super::");
    let path = path.split('#').next().unwrap_or(path);
    let base = format!("https://docs.rs/textforge/{version}/textforge");
    if path.ends_with(".md") {
        return format!("https://github.com/redlintles/textforge/blob/main/{path}");
    }
    let segs: Vec<&str> = path.split("::").filter(|s| !s.is_empty()).collect();
    match segs.split_last() {
        Some((last, mods)) if last.chars().next().is_some_and(char::is_uppercase) => {
            let prefix = if mods.is_empty() {
                String::new()
            } else {
                format!("/{}", mods.join("/"))
            };
            format!("{base}{prefix}/struct.{last}.html")
        }
        Some(_) => format!("{base}/{}/index.html", segs.join("/")),
        None => format!("{base}/index.html"),
    }
}
