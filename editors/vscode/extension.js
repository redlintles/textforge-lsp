// VS Code client for textforge-lsp. All language features live in the
// server. The platform-specific builds of this extension ship the server in
// ./server; otherwise `textforge-lsp` is taken from PATH.
const fs = require("fs");
const path = require("path");
const cp = require("child_process");
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;
let output;

/** The server to run: the setting, then the bundled binary, then PATH. */
function serverCommand(context) {
  const configured = vscode.workspace.getConfiguration("textforge").get("server.path");
  if (configured) return configured;
  const exe = process.platform === "win32" ? "textforge-lsp.exe" : "textforge-lsp";
  const bundled = path.join(context.extensionPath, "server", exe);
  if (fs.existsSync(bundled)) {
    if (process.platform !== "win32") {
      // Archives do not always keep the executable bit.
      try {
        fs.chmodSync(bundled, 0o755);
      } catch (_) {}
    }
    return bundled;
  }
  return "textforge-lsp";
}

function createClient(context) {
  const command = serverCommand(context);
  const args = vscode.workspace.getConfiguration("textforge").get("server.args") || [];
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
      outputChannel: output,
    }
  );
}

async function start(context) {
  client = createClient(context);
  try {
    await client.start();
  } catch (err) {
    vscode.window.showErrorMessage(
      `Could not start the TextForge language server (${err.message}). ` +
        `Install it with "cargo install --git https://github.com/redlintles/textforge-lsp" or set "textforge.server.path".`
    );
  }
}

async function activate(context) {
  output = vscode.window.createOutputChannel("TextForge Language Server");
  context.subscriptions.push(
    output,
    vscode.commands.registerCommand("textforge.restartServer", async () => {
      if (client) await client.stop().catch(() => {});
      await start(context);
    }),
    vscode.commands.registerCommand("textforge.showServerVersion", () => {
      cp.execFile(serverCommand(context), ["--version"], (err, stdout) => {
        if (err) vscode.window.showErrorMessage(`textforge-lsp: ${err.message}`);
        else vscode.window.showInformationMessage(stdout.trim());
      });
    })
  );
  await start(context);
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };
