import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { BUILD_APP_ARGS, BUNDLE_CONFIG } from "../../../scripts/build/build-app-macos.mjs";
import { BUILD_EXE_ARGS } from "../../../scripts/build/build-exe.mjs";
import { LOCAL_OVERLAY, RELEASE_RESOURCES, resourcesOverlay, SHIPPED_FILES, verifyShippedResources, writeLocalOverlay } from "../../../scripts/plugins-v3/release-resources.mjs";
import { MAC_SHIPPED, MAC_SIDECAR, WINDOWS_SHIPPED, WINDOWS_STAGED } from "../../../scripts/fuyu-cli/bundle.mjs";
import { macOverlay, verifyMacResources } from "../../../scripts/release/mac-build.mjs";
import { localReleaseOverlay } from "../../../scripts/release/prepare-release-config.mjs";
import { windowsOverlay } from "../../../scripts/release/windows-build.mjs";

const readJson = (path) => JSON.parse(readFileSync(path, "utf8"));

test("the host and the built-in plugins land side by side under plugins-v3", () => {
  assert.deepEqual(Object.values(RELEASE_RESOURCES).sort(), ["plugins-v3/builtins", "plugins-v3/host"]);
  for (const file of SHIPPED_FILES) assert.ok(Object.values(RELEASE_RESOURCES).some((dir) => file.startsWith(`${dir}/`)), file);
  assert.deepEqual(resourcesOverlay(), { bundle: { resources: { ...RELEASE_RESOURCES } } });
});

test("Windows, macOS and local release overlays all carry the same resources and the fuyu command", () => {
  const base = { version: "1.0.0", plugins: { updater: { pubkey: "KEY" } } };
  const win = windowsOverlay(base, "1.0.0");
  const local = localReleaseOverlay(base, { TAURI_UPDATER_PUBKEY: "KEY" });
  const mac = macOverlay();
  assert.deepEqual(win.bundle.resources, { ...RELEASE_RESOURCES, [WINDOWS_STAGED]: WINDOWS_SHIPPED });
  assert.deepEqual(local.bundle.resources, { ...RELEASE_RESOURCES, [WINDOWS_STAGED]: WINDOWS_SHIPPED });
  assert.deepEqual(mac.bundle.resources, { ...RELEASE_RESOURCES });
  assert.deepEqual(mac.bundle.externalBin, [MAC_SIDECAR]);
  assert.equal(mac.bundle.createUpdaterArtifacts, false);
});

test("installed and macOS bundle verifiers check every shipped file from the single list", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-release-resources-"));
  const appDir = join(root, "Fuyu.app");
  const resourcesDir = join(appDir, "Contents", "Resources");
  for (const file of SHIPPED_FILES) {
    const full = join(resourcesDir, file);
    mkdirSync(dirname(full), { recursive: true });
    writeFileSync(full, "ok");
  }
  verifyShippedResources(resourcesDir);
  assert.throws(() => verifyMacResources(appDir), /fuyu command/);
  mkdirSync(join(appDir, dirname(MAC_SHIPPED)), { recursive: true });
  writeFileSync(join(appDir, MAC_SHIPPED), "ok");
  verifyMacResources(appDir);

  for (const file of SHIPPED_FILES) {
    const full = join(resourcesDir, file);
    unlinkSync(full);
    assert.throws(() => verifyShippedResources(resourcesDir), new RegExp(file.replaceAll("/", "[/\\\\]")));
    assert.throws(() => verifyMacResources(appDir), new RegExp(file.replaceAll("/", "[/\\\\]")));
    writeFileSync(full, "ok");
  }
  rmSync(root, { recursive: true, force: true });
});

test("development builds leave the resources out of the tauri configs", () => {
  const releaseKeys = new Set(Object.keys(RELEASE_RESOURCES));
  const releaseValues = new Set(Object.values(RELEASE_RESOURCES));
  for (const file of ["src/desktop/tauri/tauri.conf.json", "src/desktop/tauri/tauri.macos.conf.json", BUNDLE_CONFIG]) {
    const bundle = readJson(file).bundle ?? {};
    for (const [key, value] of Object.entries(bundle.resources ?? {})) {
      assert.ok(!releaseKeys.has(key) && !releaseValues.has(value) && key !== WINDOWS_STAGED, `${file} must not bundle ${key} -> ${value}`);
    }
    assert.ok(!(bundle.externalBin ?? []).includes(MAC_SIDECAR), `${file} must not bundle ${MAC_SIDECAR}: plain cargo builds would need it built first`);
  }
});

test("build:exe on both platforms bundles the plugin host and built-in plugins through the local overlay", () => {
  for (const args of [BUILD_APP_ARGS, BUILD_EXE_ARGS]) {
    const overlays = args.flatMap((arg, index) => (args[index - 1] === "--config" ? [arg] : []));
    assert.ok(overlays.includes(LOCAL_OVERLAY), args.join(" "));
    assert.ok(!args.some((arg) => arg.includes("tauri.release.conf.json")), args.join(" "));
  }
  const root = mkdtempSync(join(tmpdir(), "fuyu-local-overlay-"));
  try {
    const file = writeLocalOverlay(root);
    assert.equal(file, join(root, LOCAL_OVERLAY));
    assert.deepEqual(readJson(file), resourcesOverlay());
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
