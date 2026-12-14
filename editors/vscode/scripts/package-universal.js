// Packages one VSIX that works on every platform, with a server per platform.
//
//   node scripts/package-universal.js <dir>
//
// <dir> holds one folder per VS Code target (linux-x64, darwin-arm64,
// win32-x64…), each with textforge-lsp or textforge-lsp.exe inside.
const fs = require("fs");
const path = require("path");
const { execFileSync } = require("child_process");

const root = path.join(__dirname, "..");
const source = process.argv[2];
if (!source || !fs.existsSync(source)) {
  console.error("usage: node scripts/package-universal.js <dir-with-one-folder-per-target>");
  process.exit(1);
}
const serverDir = path.join(root, "server");
fs.rmSync(serverDir, { recursive: true, force: true });
for (const target of fs.readdirSync(source)) {
  const exe = target.startsWith("win32") ? "textforge-lsp.exe" : "textforge-lsp";
  const from = path.join(source, target, exe);
  if (!fs.existsSync(from)) continue;
  fs.mkdirSync(path.join(serverDir, target), { recursive: true });
  fs.copyFileSync(from, path.join(serverDir, target, exe));
  fs.chmodSync(path.join(serverDir, target, exe), 0o755);
  console.log(`bundled ${target}`);
}
const vsce = path.join(root, "node_modules", "@vscode", "vsce", "vsce");
execFileSync(process.execPath, [vsce, "package"], { cwd: root, stdio: "inherit" });
fs.rmSync(serverDir, { recursive: true, force: true });
