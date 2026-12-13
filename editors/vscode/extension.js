// VS Code client for textforge-lsp. All language features live in the
// server; this file only starts it for .textforge/.tft files.
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

function createClient() {
  const config = vscode.workspace.getConfiguration("textforge");
  const command = config.get("server.path") || "textforge-lsp";
  const args = config.get("server.args") || [];
  const executable = { command, args };
  return new LanguageClient(
    "textforge",
    "TextForge Language Server",
    { run: executable, debug: executable },
    {
      documentSelector: [
        { scheme: "file", language: "textforge" },
        { scheme: "untitled", language: "textforge" },
      ],
    }
  );
}

async function start() {
  client = createClient();
  try {
    await client.start();
  } catch (err) {
    vscode.window.showErrorMessage(
      `Could not start textforge-lsp (${err.message}). Install it with "cargo install --git https://github.com/redlintles/textforge-lsp" or set "textforge.server.path".`
    );
  }
}

async function activate(context) {
  context.subscriptions.push(
    vscode.commands.registerCommand("textforge.restartServer", async () => {
      if (client) await client.stop().catch(() => {});
      await start();
    })
  );
  await start();
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };
