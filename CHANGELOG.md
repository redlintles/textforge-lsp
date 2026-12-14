# Changelog

## Unreleased

- Relicensed from GPL-3.0 to MIT OR Apache-2.0, at your option

## 0.1.0

First release.

- Language server and VS Code extension. TextForge language for `.textforge` and `.tft` files, and for files whose
  first line is a `#!… txf` shebang
- File icons for pipelines and for bytecode (`.textforgebc`, `.tfb`)
- `.txfrc` validation with TextForge's JSON schema
- Bundled `textforge-lsp` 0.1.0 (TextForge 0.4.0): completion with snippets,
  documentation on hover for every point of a line, signature help,
  diagnostics from TextForge's own parser, quick fixes, go to definition,
  references, rename, outline, formatting and semantic highlighting
