<p align="center">
  <img src="https://raw.githubusercontent.com/redlintles/textforge-lsp/main/editors/vscode/icon.png" width="128" alt="TextForge">
</p>

<h1 align="center">TextForge for Visual Studio Code</h1>

<p align="center">
  Full language support for <a href="https://crates.io/crates/textforge">TextForge</a>,
  the DSL for building text-processing pipelines.
</p>

---

TextForge pipelines are lists of single-purpose instructions applied to a text
in order: trim, replace, delete lines, change case, loop, branch… This
extension makes writing them comfortable: every instruction is completed and
documented as you type, mistakes are reported by TextForge's own parser before
you run anything, and the editor understands variables, blocks and expressions
well enough to navigate and rename them.

```textforge
// Clean a text, then greet whoever is named in `who`.
var who = 'world';
tbs;
raw "\s+" ' ';
ate ', {{who}}!';
iter 3 times ate '[[__COUNTER__]]';
```

The language server, `textforge-lsp`, is **bundled**: install the extension and
open a `.textforge` file, there is nothing else to set up.

## Features

### Completion with snippets

Start typing on an empty line and every instruction is offered with its
syntax and a one-line summary. Accepting one inserts a snippet with a tab stop
for each parameter:

```text
rn▏  →  rnw ‹pattern› ‹text› ‹n›;
```

Completion follows the grammar of the line:

| Where the cursor is | What is offered |
|---|---|
| Start of a line | Every instruction (90 in TextForge 0.4.0) |
| After `do`, `assoc`, `times`, `apply`, `tryi` | Instructions again, nested in the outer one |
| Where a keyword is expected | That keyword (`do`, `assoc`, `apply`, `times`, `in`, `add`, `=`) |
| After `cblk` | Blocks defined with `blk` |
| After `rmape` | Replacement maps defined with `rmapd` |
| After `mutv` | Mutable variables |
| After `unorm` | `nfc`, `nfd`, `nfkc`, `nfkd` |
| Inside `{{ }}` or `[[ ]]` | Variables of the pipeline and built-ins (`__LINES__`, `__COUNTER__`…) |
| File parameters (`wtf`, `apf`, `ppf`, `inf`, `ppjn`) | Files and folders, relative to the pipeline |

### Documentation on hover, everywhere

Hover any point of a line to learn what it means:

- **An instruction name**: its syntax, parameters, full description and
  examples, taken from the TextForge crate's own documentation, with a link to
  docs.rs.
- **A keyword** such as `assoc` or `do`: what the keyword does, followed by the
  documentation of the instruction it belongs to.
- **A parameter**: its type (number, regular expression, replacement
  template, file path, variable or block name…), what it means for this
  instruction and the value written. Invalid numbers are flagged.
- **`{{name}}`**: the variable or built-in it reads and where it is defined.
- **Inside `[[ expressions ]]`** and the expression of `eval`: every variable,
  function (`len`, `str::trim`, `math::pow`…), operator and literal.
- **A nested instruction**: which parameter of the outer instruction it fills.

### Signature help

While you type the parameters, the syntax of the instruction stays visible
with the current parameter highlighted.

### Diagnostics from TextForge itself

Every line is checked by **the TextForge parser**, and literal parameters are
bound the way a run binds them. What the editor reports is what TextForge
would report: wrong number or type of parameters, invalid regular
expressions, unknown Unicode forms, unclosed quotes, a missing `;`.

On top of that, the extension warns about variables, blocks and replacement
maps that are used but never defined, and about `mutv` on a variable declared
with `val`.

### Quick fixes

- Unknown instruction: *Replace with `tua`* (closest names first).
- Missing `;`: *Add `;`*.
- Undefined variable: *Declare it at the top of the pipeline*.

### Navigation and refactoring

For variables (`var`, `val`, `eval … in`), blocks (`blk`, `cblk`) and
replacement maps (`rmapd`, `rmape`):

- **Go to Definition** (F12) and **Find All References** (Shift+F12)
- **Highlight** of every occurrence
- **Rename Symbol** (F2), including inside `{{ }}` and `[[ ]]`
- **Outline** and breadcrumbs list them

### Formatting

**Format Document** normalizes spacing: one space between words, the `;`
right after the last one, no trailing whitespace. Quoted text and indentation
are never changed.

### Highlighting and icons

A TextMate grammar colors files as soon as they open, and the language server
refines the colors with semantic highlighting: transforms and control
instructions, keywords, strings, numbers, variables, expressions and
comments. Pipelines and bytecode files get their own icons in the explorer.

### `.txfrc` configuration

`.txfrc` files, the configuration of the `txf` command-line program, are
validated and completed with TextForge's JSON schema.

## File types

| Files | Language | What you get |
|---|---|---|
| `.textforge`, `.tft` | TextForge | Everything above |
| No extension, first line `#!/usr/bin/env txf` | TextForge | Everything above |
| `.textforgebc`, `.tfb` | TextForge Bytecode | Icon (binary files are not edited) |
| `.txfrc` | JSON | Schema validation and completion |

To use another extension, map it in your settings:

```json
"files.associations": { "*.atp": "textforge" }
```

## Settings

| Setting | Default | Description |
|---|---|---|
| `textforge.server.path` | `""` | Path to a `textforge-lsp` executable. Empty uses the bundled server, or `textforge-lsp` from `PATH` on platforms without one. |
| `textforge.server.args` | `[]` | Extra arguments for the server. |
| `textforge.trace.server` | `"off"` | `messages` or `verbose` logs the LSP traffic in *Output › TextForge Language Server*. |

## Commands

| Command | What it does |
|---|---|
| **TextForge: Restart Language Server** | Restarts the server, for example after changing `textforge.server.path`. |
| **TextForge: Show Language Server Version** | Shows the versions of the server and of the TextForge crate it uses. |

## Platforms

The server is bundled for Linux, macOS and Windows, on x64 and arm64. On
any other platform, install it with Cargo and the extension finds it on
`PATH`:

```bash
cargo install --git https://github.com/redlintles/textforge-lsp
```

## Troubleshooting

- **No completion or hover**: check that the language mode in the status bar
  is *TextForge*, then look at *Output › TextForge Language Server*.
- **The file icon does not change**: icon themes may replace language icons;
  try the default *Seti* theme.
- **The server does not start**: run *TextForge: Show Language Server
  Version*. If it fails, set `textforge.server.path` to a working
  `textforge-lsp`.

## Other editors

The same language server works in Helix, Neovim, Sublime Text, Emacs, Kate
and any editor with an LSP client. See the
[repository](https://github.com/redlintles/textforge-lsp#editor-setup) for
ready-to-use configurations.

## Links

- [TextForge on crates.io](https://crates.io/crates/textforge) and its
  [documentation](https://docs.rs/textforge)
- [textforge-lsp repository](https://github.com/redlintles/textforge-lsp)
- [Report an issue](https://github.com/redlintles/textforge-lsp/issues)

## License

Licensed under either of the Apache License, Version 2.0 or the MIT license,
at your option. See [LICENSE](LICENSE).
