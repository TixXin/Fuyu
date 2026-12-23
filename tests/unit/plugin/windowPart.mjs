import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { basename, join } from "node:path";
import { after } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";

const ROOT = fileURLToPath(new URL("../../../", import.meta.url));
const OFFICIAL = join(ROOT, "plugins", "v3", "official");
const CACHE = join(ROOT, "node_modules", ".cache", "fuyu-window-part-tests");
const esbuild = createRequire(join(ROOT, "packages", "plugin-cli", "package.json"))("esbuild");
const UI = join(ROOT, "packages", "plugin-base", "src", "client", "ui.mjs");
const EXTERNAL = ["react", "react/jsx-runtime", "react-dom"];

let outDir = null;

export async function loadWindowPart(plugin, entry) {
  if (!outDir) {
    mkdirSync(CACHE, { recursive: true });
    outDir = mkdtempSync(join(CACHE, "run-"));
    after(() => rmSync(outDir, { recursive: true, force: true }));
  }
  const outfile = join(outDir, `${plugin}-${basename(entry).replace(/\W/g, "-")}.mjs`);
  await esbuild.build({
    entryPoints: [join(OFFICIAL, plugin, "src", entry)],
    outfile,
    bundle: true,
    external: EXTERNAL,
    alias: { "fuyu-plugin/ui": UI },
    platform: "node",
    format: "esm",
    target: "node22",
    jsx: "automatic",
    loader: { ".css": "empty" },
    logLevel: "silent",
  });
  return (await import(pathToFileURL(outfile).href)).default;
}
