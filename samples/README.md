# Samples

One file for every file type TextForge uses, to debug the language server
and the editor integrations.

| File | Type | What to expect |
|---|---|---|
| `demo.textforge` | Text pipeline (`.textforge`) | Every feature, and four deliberate errors at the end (unknown instruction, bad number, bad regex, `mutv` on a `val`). |
| `clean.tft` | Text pipeline, short extension (`.tft`) | No diagnostics. Source of the two bytecode files. |
| `clean.textforgebc` | Bytecode pipeline (`.textforgebc`) | Binary: bytecode icon, no language server. |
| `clean.tfb` | Bytecode pipeline, short extension (`.tfb`) | Same bytecode as above. |
| `run-me` | Text pipeline without extension, `#!/usr/bin/env txf` shebang | Recognized by its first line; no diagnostics. |
| `.txfrc` | `txf` CLI configuration (JSON) | Validated by TextForge's schema in VS Code. |

The bytecode files are generated, and checked to produce the same output as
`clean.tft`, with:

```bash
cargo run --example gen_samples
```
