import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { stageWindowsMsix, windowsArtifact, windowsFiles, windowsOverlay } from "../../../scripts/release/windows-build.mjs";
import { RELEASE_RESOURCES } from "../../../scripts/plugins-v3/release-resources.mjs";
import { WINDOWS_SHIPPED, WINDOWS_STAGED } from "../../../scripts/fuyu-cli/bundle.mjs";

const config = (version, pubkey = "PUBKEY") => ({ version, plugins: { updater: { pubkey } } });

test("the CI build ships the shipped public key and makes no updater signatures", () => {
  assert.deepEqual(windowsOverlay(config("0.3.9"), "0.3.9"), {
    plugins: { updater: { pubkey: "PUBKEY" } },
    bundle: { createUpdaterArtifacts: false, resources: { ...RELEASE_RESOURCES, [WINDOWS_STAGED]: WINDOWS_SHIPPED } },
  });
});

test("a beta gets a numeric MSI version", () => {
  assert.deepEqual(windowsOverlay(config("0.3.9-beta.2"), "0.3.9-beta.2").bundle.windows, { wix: { version: "0.3.9.2" } });
});

test("a missing public key or another version stops the build", () => {
  assert.throws(() => windowsOverlay(config("0.3.9", " "), "0.3.9"), /pubkey/);
  assert.throws(() => windowsOverlay(config("0.3.8"), "0.3.9"), /not 0\.3\.9/);
});

test("the artifact is named by version and laid out like a local release folder", () => {
  assert.equal(windowsArtifact("0.3.9"), "fuyu-windows-0.3.9");
  const dir = mkdtempSync(join(tmpdir(), "fuyu-win-"));
  mkdirSync(join(dir, "bundle", "msi"), { recursive: true });
  writeFileSync(join(dir, "bundle", "msi", "Fuyu_0.3.9.2_x64_en-US.msi"), "");
  const files = windowsFiles(dir, "0.3.9-beta.2");
  assert.equal(files.installer, join(dir, "bundle", "nsis", "Fuyu_0.3.9-beta.2_x64-setup.exe"));
  assert.equal(files.msi, join(dir, "bundle", "msi", "Fuyu_0.3.9.2_x64_en-US.msi"));
  assert.equal(files.exe, join(dir, "fuyu.exe"));
  assert.equal(files.msix, null);
  assert.equal(windowsFiles(join(dir, "none"), "0.3.9").msi, null);
});

test("stable releases stage the built MSIX and checksum while betas skip it", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-win-msix-"));
  try {
    const releaseDir = join(dir, "release");
    const outDir = join(dir, "msix-out");
    mkdirSync(join(releaseDir, "bundle", "msix"), { recursive: true });
    writeFileSync(join(releaseDir, "bundle", "msix", "tixxin.32360F23C93D_0.3.16.0_x64.msix"), "msix-bytes");
    writeFileSync(join(releaseDir, "bundle", "msix", "tixxin.32360F23C93D_0.3.16.0_x64.msix.sha256"), "hash\n");

    assert.equal(stageWindowsMsix(releaseDir, "0.3.16-beta.1", outDir), null);
    assert.equal(existsSync(outDir), false);

    const staged = stageWindowsMsix(releaseDir, "0.3.16", outDir);
    assert.equal(staged, join(outDir, "tixxin.32360F23C93D_0.3.16.0_x64.msix"));
    assert.equal(readFileSync(staged, "utf8"), "msix-bytes");
    assert.equal(readFileSync(`${staged}.sha256`, "utf8"), "hash\n");
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
