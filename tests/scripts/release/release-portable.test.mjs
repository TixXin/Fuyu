import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import test from "node:test";
import { readZip } from "../../../packages/plugin-manifest/src/zip.mjs";
import { downloadLinks } from "../../../scripts/release/notes-draft.mjs";
import { portableResources, windowsFiles, windowsOverlay, writeWindowsPortable } from "../../../scripts/release/windows-build.mjs";

const VERSION = "0.3.16-beta.1";

function put(path, text) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}

function fakeBuild(root) {
  const tauriDir = join(root, "src", "desktop", "tauri");
  const releaseDir = join(tauriDir, "target", "release");
  put(join(releaseDir, "fuyu.exe"), "island");
  put(join(tauriDir, "target", "plugins-v3", "host", "main.mjs"), "host");
  put(join(tauriDir, "target", "plugins-v3", "builtins", "builtins.json"), "{}");
  put(join(tauriDir, "target", "plugins-v3", "builtins", "weather", "island.mjs"), "weather");
  put(join(tauriDir, "target", "fuyu-cli", "fuyu.exe"), "cli");
  return { tauriDir, releaseDir };
}

test("the portable zip ships exactly the files the installer ships, plus the portable marker", () => {
  const installer = windowsOverlay({ version: VERSION, plugins: { updater: { pubkey: "KEY" } } }, VERSION).bundle.resources;
  assert.deepEqual(portableResources(), installer);

  const root = mkdtempSync(join(tmpdir(), "fuyu-portable-"));
  try {
    const { tauriDir, releaseDir } = fakeBuild(root);
    const zip = writeWindowsPortable(releaseDir, VERSION, tauriDir);
    assert.equal(zip, windowsFiles(releaseDir, VERSION).portable);
    const files = Object.fromEntries(readZip(readFileSync(zip), { maxFiles: 100, maxUnpackedBytes: 1 << 20 }).map(({ path, data }) => [path, data.toString("utf8")]));
    assert.deepEqual(Object.keys(files).sort(), [
      "Fuyu/bin/fuyu.exe",
      "Fuyu/fuyu-portable.txt",
      "Fuyu/fuyu.exe",
      "Fuyu/plugins-v3/builtins/builtins.json",
      "Fuyu/plugins-v3/builtins/weather/island.mjs",
      "Fuyu/plugins-v3/host/main.mjs",
    ]);
    assert.equal(files["Fuyu/fuyu.exe"], "island");
    assert.equal(files["Fuyu/bin/fuyu.exe"], "cli");
    assert.equal(files["Fuyu/plugins-v3/host/main.mjs"], "host");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("a build without the plugin host cannot become a portable zip", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-portable-"));
  try {
    const { tauriDir, releaseDir } = fakeBuild(root);
    rmSync(join(tauriDir, "target", "plugins-v3", "host"), { recursive: true });
    assert.throws(() => writeWindowsPortable(releaseDir, VERSION, tauriDir), /plugins-v3[\\/]host/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("both halves of the release notes link to the portable zip the release uploads", () => {
  const name = basename(windowsFiles("release", VERSION).portable);
  const url = `https://github.com/TixXin/fuyu/releases/download/v${VERSION}/${name}`;
  const links = downloadLinks(VERSION);
  assert.ok(links.zh.includes(`(${url})`) && links.zh.includes(`(https://gh-proxy.org/${url})`));
  assert.ok(links.en.includes(`(${url})`));
});
