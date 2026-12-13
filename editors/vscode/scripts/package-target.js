// Packages a platform-specific VSIX with the language server inside.
//
//   node scripts/package-target.js <vscode-target> <path-to-textforge-lsp>
//
// vscode-target: linux-x64, linux-arm64, darwin-x64, darwin-arm64,
// win32-x64 or win32-arm64. Without arguments, packages the current
// platform with ../../target/release/textforge-lsp.
const fs = require("fs");
const path = require("path");
const { execFileSync } = require("child_process");

const root = path.join(__dirname, "..");
const target = process.argv[2] || `${process.platform}-${process.arch}`;
const exe = target.startsWith("win32") ? "textforge-lsp.exe" : "textforge-lsp";
const binary = process.argv[3] || path.join(root, "..", "..", "target", "release", exe);

if (!fs.existsSync(binary)) {
  console.error(`No server binary at ${binary}; build it with "cargo build --release".`);
  process.exit(1);
}
const serverDir = path.join(root, "server");
fs.rmSync(serverDir, { recursive: true, force: true });
fs.mkdirSync(serverDir);
fs.copyFileSync(binary, path.join(serverDir, exe));
fs.chmodSync(path.join(serverDir, exe), 0o755);

const vsce = path.join(root, "node_modules", "@vscode", "vsce", "vsce");
execFileSync(process.execPath, [vsce, "package", "--target", target], { cwd: root, stdio: "inherit" });
fs.rmSync(serverDir, { recursive: true, force: true });
