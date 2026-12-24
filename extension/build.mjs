import { cp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(fileURLToPath(import.meta.url));
const dist = join(root, "dist");
const shared = ["background.js", "content.js", "blob-hook.js", "popup.html", "popup.css", "popup.js"];

async function copyCommon(target) {
  await mkdir(join(target, "icons"), { recursive: true });
  for (const file of shared) {
    await cp(join(root, file), join(target, file));
  }
  await cp(join(root, "icons"), join(target, "icons"), { recursive: true });
}

async function build(target, manifestName) {
  if (existsSync(target)) await rm(target, { recursive: true, force: true });
  await mkdir(target, { recursive: true });
  await copyCommon(target);
  const manifest = JSON.parse(await readFile(join(root, manifestName), "utf8"));
  await writeFile(
    join(target, "manifest.json"),
    `${JSON.stringify(manifest, null, 2)}\n`,
  );
}

await build(join(dist, "chrome"), "manifest.chrome.json");
await build(join(dist, "firefox"), "manifest.firefox.json");
console.log("FDMX extension built:");
console.log("  extension/dist/chrome   -> load unpacked in Chrome, Edge, Brave, Vivaldi or Opera");
console.log("  extension/dist/firefox  -> load temporary add-on in Firefox (about:debugging)");
