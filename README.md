<p align="center"><img src="assets/textforge-icon.svg" width="128" alt="TextForge"></p>

# textforge-lsp

A [Language Server](https://microsoft.github.io/language-server-protocol/) for
[TextForge](https://crates.io/crates/textforge) pipelines (`.textforge` and
`.tft` files). One small binary, no runtime dependencies, speaking LSP over
stdin/stdout, so it works in **any editor with an LSP client** on **Linux,
macOS and Windows**.

Built with [`tower-lsp-server`](https://crates.io/crates/tower-lsp-server)
(the maintained community fork of `tower-lsp`) on top of the `textforge`
crate itself.

## Features

| Feature | What you get |
|---|---|
| **Completion** | Every instruction (90 in TextForge 0.4.0) with its syntax and summary, inserted as a snippet with tab stops (`rnw ${1:pattern} ${2:text} ${3:n};`). Context aware: nested instructions after `do` / `assoc` / `times` / `apply` / `tryi`, the keyword expected next (`do`, `apply`, `=`…), block names after `cblk`, map names after `rmape`, mutable variables after `mutv`, `nfc`/`nfd`/`nfkc`/`nfkd` after `unorm`, variables and built-ins inside `{{ }}` and `[[ ]]`, and file paths for `wtf`, `apf`, `ppf`, `inf` and `ppjn`. |
| **Hover documentation** | Every point of a line explains itself. On an instruction name, or on one of its keywords (`assoc`, `do`, `apply`, `times`, `=`, `in`, `add`), the full documentation of the instruction: syntax, parameters, description, examples and a docs.rs link. On a parameter, its type (number, regular expression, replacement template, file path, variable or block name…), what it means for that instruction and the value written, then the instruction. Inside `{{name}}` and `[[ expressions ]]` (and the expression of `eval`), each variable, built-in, function (`len`, `str::trim`, `math::pow`…) and operator. On a nested instruction, which parameter of the outer one it fills; on `;`, the instruction it ends. |
| **Signature help** | The syntax of the instruction being typed, with the current parameter highlighted, updated at every space. |
| **Diagnostics** | Each line is checked by **TextForge's own parser** (`read_from_text`), and literal parameters are bound the way a run binds them, so you see exactly the errors TextForge would report: wrong parameter count or type, invalid regular expressions, unknown Unicode forms, unclosed quotes, missing `;`… Plus warnings for undefined variables, blocks and replacement maps, and `mutv` on a `val`. |
| **Quick fixes** | "Did you mean `tua`?" for unknown instructions, add a missing `;`, declare an undefined variable. |
| **Navigation** | Go to definition, find references, highlight occurrences and rename for variables (`var`, `val`, `eval … in`), blocks (`blk`/`cblk`) and replacement maps (`rmapd`/`rmape`). Document outline lists them. |
| **Formatting** | Normalizes spacing (one space between words, `;` right after the last one, trailing whitespace) without touching quoted text. |
| **Semantic highlighting** | Instructions, keywords, strings, numbers, `{{variables}}`, `[[expressions]]` and comments, for editors that support semantic tokens (VS Code, Neovim, Sublime, Zed, Emacs…). |

Positions are exchanged in UTF-8 when the editor supports it and in UTF-16
otherwise, so accents and emoji never shift a diagnostic or a completion.

## Install

You need the server binary, `textforge-lsp`, on your `PATH`.

**With Cargo** (any OS, Rust 1.89+):

```bash
cargo install --git https://github.com/redlintles/textforge-lsp
```

**From a release**: download the archive for your platform from the
Releases page (Linux x86_64/arm64, macOS Intel/Apple Silicon, Windows
x86_64/arm64), extract it and put `textforge-lsp` (`textforge-lsp.exe` on
Windows) in a folder on your `PATH`.

**From source**:

```bash
git clone https://github.com/redlintles/textforge-lsp
cd textforge-lsp
cargo install --path .
```

Check it with `textforge-lsp --version`. `textforge-lsp --list` prints every
instruction with its syntax.

## File types

These are the extensions TextForge itself accepts (`check_file_path` in
`textforge::utils::validations`, version 0.4.0):

| Extension | What | Handled by |
|---|---|---|
| `.textforge`, `.tft` | Text pipeline | Language server, highlighting, icon |
| `.textforgebc`, `.tfb` | Bytecode pipeline (`bytecode` feature) | Icon only (binary file) |
| `.txfrc` | JSON configuration of the `txf` CLI | JSON schema (VS Code) |
| no extension, `#!/usr/bin/env txf` | Executable text pipeline | Recognized by its first line |

## Editor setup

All configurations start the same command, `textforge-lsp`, with no
arguments. Ready-to-use files are in [`editors/`](editors).

### VS Code (and VSCodium, Cursor…)

The **TextForge** extension in [`editors/vscode`](editors/vscode) gives full
language support: the `textforge` language (`.textforge`, `.tft`, and files
whose first line is a `#!… txf` shebang), file icons for pipelines and for
bytecode (`.textforgebc`, `.tfb`), validation of `.txfrc` files with
TextForge's JSON schema, a TextMate grammar,
comment toggling and the language server, **bundled** in the
platform-specific packages. Each release attaches one `.vsix` per platform
(`linux-x64`, `linux-arm64`, `darwin-x64`, `darwin-arm64`, `win32-x64`,
`win32-arm64`):

```bash
code --install-extension textforge-linux-x64-0.1.0.vsix
```

To build it yourself for your platform:

```bash
cargo build --release
cd editors/vscode
npm install
node scripts/package-target.js      # creates textforge-<platform>-0.1.0.vsix
```

`textforge.server.path` overrides the bundled server (empty by default).
**TextForge: Restart Language Server** and **TextForge: Show Language Server
Version** are in the command palette.

### Helix

Append [`editors/helix/languages.toml`](editors/helix/languages.toml) to
`~/.config/helix/languages.toml` (Windows: `%AppData%\helix\languages.toml`).
Check with `hx --health textforge`. Helix highlights through tree-sitter
grammars, which TextForge does not have yet, so files get every LSP feature
but no syntax colors.

### Neovim

Copy [`editors/neovim/textforge.lua`](editors/neovim/textforge.lua) to
`~/.config/nvim/plugin/` (Windows: `%LOCALAPPDATA%\nvim\plugin\`). It uses
`vim.lsp.config`/`vim.lsp.enable` on Neovim 0.11+ and `vim.lsp.start` on 0.9
and 0.10. Semantic highlighting works out of the box.

### Sublime Text

1. Install the **LSP** package from Package Control.
2. Copy [`TextForge.sublime-syntax`](editors/sublime/TextForge.sublime-syntax)
   and [`Comments.tmPreferences`](editors/sublime/Comments.tmPreferences) to
   your `Packages/User` folder (*Preferences › Browse Packages…*).
3. Add the client from
   [`LSP.sublime-settings`](editors/sublime/LSP.sublime-settings) to
   *Preferences › Package Settings › LSP › Settings*.

### Emacs (Eglot, Emacs 29+)

Load [`editors/emacs/textforge.el`](editors/emacs/textforge.el) from your init
file: `(load "/path/to/textforge.el")`. It defines `textforge-mode` and starts
Eglot for it. With lsp-mode instead, register
`(lsp-register-client (make-lsp-client :new-connection (lsp-stdio-connection "textforge-lsp") :major-modes '(textforge-mode) :server-id 'textforge-lsp))`.

### Kate / KDevelop

Copy [`editors/kate/textforge.xml`](editors/kate/textforge.xml) to
`~/.local/share/org.kde.syntax-highlighting/syntax/` and add the server from
[`editors/kate/lsp-client.json`](editors/kate/lsp-client.json) in
*Settings › Configure Kate › LSP Client › User Server Settings*.

### Other editors

Any LSP client works: run `textforge-lsp` over stdio for files with the
`.textforge` or `.tft` extension (and, if the editor can, files starting with
a `#!… txf` shebang). The server itself never looks at file names: the editor
decides which files it receives, so other extensions only need a mapping in
the editor (in VS Code: `"files.associations": { "*.atp": "textforge" }`). Zed needs an extension with a tree-sitter
grammar to register a new language, which is planned.

## How it stays in sync with TextForge

The server does not keep its own copy of the language:

- **Parsing and errors** come from the `textforge` crate's parser and
  instruction table at run time. When TextForge accepts or rejects a line,
  so does the editor.
- **Parameter types** (text, number, keyword, nested instruction) come from
  the same instruction table the parser uses.
- **Documentation** (`data/instructions.json`) is extracted from the
  crate's rustdoc by `cargo run --example gen_docs`. CI fails if it is out of
  date, and a test checks that every documented syntax matches the parser.

Upgrading to a new TextForge release is: bump `textforge` in `Cargo.toml`,
run `cargo run --example gen_docs`, run `cargo test`.

### Reusing the TextForge parser

TextForge 0.4.0 exposes its line parser (`text::reader::read_from_text`) and
instruction table (`globals::table::TOKEN_TABLE`) only with the
`test_access` feature, which this server enables. A public, stable
introspection API in TextForge (parse one line, list instructions with their
syntax) would let the server drop that feature.

## Development

```bash
cargo test                        # unit tests + an end-to-end LSP session over stdio
cargo run --example gen_docs      # regenerate data/instructions.json
cargo build --release
```

[`samples/`](samples) has one file per TextForge file type (text, bytecode,
shebang, `.txfrc`); `samples/demo.textforge` exercises most features.
The code is split into `lexer.rs` (span-preserving line lexer),
`catalog.rs` (instructions and their docs), `document.rs` (per-file
analysis: slots, definitions, references), `features.rs` (all LSP features
as pure functions) and `server.rs` (the `tower-lsp-server` backend).

## Releasing

1. Set the same version in `Cargo.toml` and `editors/vscode/package.json`,
   and add it to both `CHANGELOG.md` files.
2. Push a tag `vX.Y.Z`. The `Release` workflow builds the server for six
   platforms, packages one VS Code extension per platform with the server
   inside, attaches everything to a GitHub release and publishes the
   extensions to the VS Code Marketplace (`VSCE_PAT` secret) and Open VSX
   (`OVSX_PAT` secret). A store whose secret is missing is skipped.
   The release also has `textforge-X.Y.Z.vsix`, one package with the server
   for every platform, which can be uploaded by hand on the Marketplace's
   publisher page (*New extension › Visual Studio Code*) without any token.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
