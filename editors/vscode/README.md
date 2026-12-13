# TextForge for VS Code

Language support for [TextForge](https://crates.io/crates/textforge) pipelines
(`.textforge`, `.tft`): completion with snippets, documentation on hover,
signature help, diagnostics from TextForge's own parser, quick fixes, go to
definition, rename, formatting and syntax highlighting.

All features come from the [`textforge-lsp`](https://github.com/redlintles/textforge-lsp)
server, which must be installed and on your `PATH`:

```bash
cargo install --git https://github.com/redlintles/textforge-lsp
```

Or set `textforge.server.path` to the full path of the executable.
