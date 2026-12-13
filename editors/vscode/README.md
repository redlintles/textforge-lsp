<p align="center"><img src="icon.png" width="128" alt="TextForge"></p>

# TextForge for VS Code

Full language support for [TextForge](https://crates.io/crates/textforge)
pipelines (`.textforge`, `.tft`, and files starting with a `#!… txf` shebang):

- Syntax and semantic highlighting, file icons for pipelines (`.textforge`,
  `.tft`) and bytecode (`.textforgebc`, `.tfb`)
- Validation and completion of `.txfrc` files (the `txf` CLI configuration)
  with TextForge's JSON schema
- Completion of every instruction, inserted as a snippet, plus keywords,
  variables, built-ins, blocks, maps and file paths
- Documentation on hover for every point of a line: instructions, keywords,
  parameters (with their type), variables, and the functions and operators of
  `[[ expressions ]]`
- Signature help while typing
- Diagnostics from TextForge's own parser, with quick fixes
- Go to definition, references, rename, outline and formatting

The language server, [`textforge-lsp`](https://github.com/redlintles/textforge-lsp),
is bundled for Linux, macOS and Windows (x64 and arm64). To use another build,
set `textforge.server.path`.
