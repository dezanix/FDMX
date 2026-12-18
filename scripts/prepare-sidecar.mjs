import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { homedir } from "node:os";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const exe = process.platform === "win32" ? "fdmx-nmh.exe" : "fdmx-nmh";
const triple = process.arch === "arm64" ? "aarch64-pc-windows-msvc" : "x86_64-pc-windows-msvc";

function cargoCommand() {
  if (process.platform !== "win32") return "cargo";
  const local = join(homedir(), ".cargo", "bin", "cargo.exe");
  return existsSync(local) ? local : "cargo";
}

const cargo = cargoCommand();
console.log(`[sidecar] building fdmx-nmh with ${cargo}`);
const build = spawnSync(cargo, ["build", "-p", "fdmx-nmh", "--release"], {
  cwd: root,
  stdio: "inherit",
  env: process.env,
});
if (build.status !== 0) {
  console.error("[sidecar] cargo build failed");
  process.exit(build.status || 1);
}

const source = join(root, "target", "release", exe);
if (!existsSync(source)) {
  console.error(`[sidecar] missing ${source}`);
  process.exit(1);
}

const outDir = join(root, "src-tauri", "binaries");
mkdirSync(outDir, { recursive: true });
const target = join(outDir, `fdmx-nmh-${triple}${process.platform === "win32" ? ".exe" : ""}`);
copyFileSync(source, target);
console.log(`[sidecar] ${source} -> ${target}`);
console.log("[sidecar] ffmpeg and yt-dlp are detected at runtime and are not bundled.");
