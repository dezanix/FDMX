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

const ytdlp = join(outDir, `yt-dlp-${triple}${process.platform === "win32" ? ".exe" : ""}`);
if (!existsSync(ytdlp)) {
  console.error(`[sidecar] missing ${ytdlp}`);
  console.error("[sidecar] place a yt-dlp binary there before building, or install yt-dlp and copy it.");
  process.exit(1);
}
console.log(`[sidecar] found ${ytdlp}`);

const ffmpegName = process.platform === "win32" ? "ffmpeg.exe" : "ffmpeg";
const ffmpeg = join(outDir, `ffmpeg-${triple}${process.platform === "win32" ? ".exe" : ""}`);
if (!existsSync(ffmpeg)) {
  const lookup = spawnSync(process.platform === "win32" ? "where.exe" : "which", [ffmpegName], {
    encoding: "utf8",
  });
  const found = lookup.status === 0
    ? lookup.stdout.split(/\r?\n/).map((line) => line.trim()).find((line) => line && existsSync(line))
    : "";
  if (!found) {
    console.error(`[sidecar] missing ${ffmpeg}`);
    console.error("[sidecar] install FFmpeg or place ffmpeg next to the app before building.");
    process.exit(1);
  }
  copyFileSync(found, ffmpeg);
  console.log(`[sidecar] ${found} -> ${ffmpeg}`);
}
console.log(`[sidecar] found ${ffmpeg}`);
