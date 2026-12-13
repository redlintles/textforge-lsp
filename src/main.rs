//! `textforge-lsp`: a Language Server for TextForge pipelines
//! (`.textforge` / `.tft` files). It speaks LSP over stdin/stdout, so it
//! works with any editor that has an LSP client.

mod catalog;
mod document;
mod expr;
mod features;
mod lexer;
mod position;
mod server;

use tower_lsp_server::{LspService, Server};

const HELP: &str = "\
textforge-lsp — Language Server for TextForge pipelines (.textforge, .tft)

USAGE:
    textforge-lsp [--stdio]      Run the server over stdin/stdout (default)
    textforge-lsp --version      Print versions
    textforge-lsp --list         List every instruction with its syntax
    textforge-lsp --help         Show this help

Configure your editor to start `textforge-lsp` for `.textforge`/`.tft` files.
See the README for Helix, VS Code, Sublime Text, Neovim, Zed, Emacs and Kate.";

#[tokio::main]
async fn main() {
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--version" | "-V" => {
                println!(
                    "textforge-lsp {} (textforge {})",
                    env!("CARGO_PKG_VERSION"),
                    catalog::CATALOG.textforge_version
                );
                return;
            }
            "--help" | "-h" => {
                println!("{HELP}");
                return;
            }
            "--list" => {
                use std::io::Write;
                let mut out = std::io::stdout().lock();
                for i in &catalog::CATALOG.instructions {
                    // Stop quietly when the reader goes away (`| head`).
                    if writeln!(out, "{:<45} {}", i.syntax, i.summary.replace('`', "")).is_err() {
                        break;
                    }
                }
                return;
            }
            // Editors pass these; stdio is the only transport.
            "--stdio" => {}
            other if other.starts_with("--clientProcessId") => {}
            other => {
                eprintln!("textforge-lsp: unknown argument `{other}`\n\n{HELP}");
                std::process::exit(2);
            }
        }
    }

    let (service, socket) = LspService::new(server::Backend::new);
    Server::new(tokio::io::stdin(), tokio::io::stdout(), socket)
        .serve(service)
        .await;
}
