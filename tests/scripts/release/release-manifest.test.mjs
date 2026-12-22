import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { signedVersion } from "../../../scripts/release/signed-version.mjs";
import { minisignSignature } from "./fakeSignature.mjs";

const script = fileURLToPath(new URL("../../../scripts/release/make-latest-json.mjs", import.meta.url));
const signature = (file, version = "0.2.12") => minisignSignature(`timestamp:1\tfile:${file}\tversion:${version}`);
const NSIS_SIG = signature("fly-island_0.2.12_x64-setup.exe");
const MSI_SIG = signature("fly-island_0.2.12_x64_en-US.msi");
const MAC_SIG = signature("Fuyu_0.2.12_aarch64.app.tar.gz");

function fixture({ msiSignature = true, nsisSignature = NSIS_SIG } = {}) {
  const root = mkdtempSync(join(tmpdir(), "focusd-manifest-test-"));
  const nsis = join(root, "src/desktop/tauri/target/release/bundle/nsis");
  const msi = join(root, "src/desktop/tauri/target/release/bundle/msi");
  mkdirSync(nsis, { recursive: true });
  mkdirSync(msi, { recursive: true });
  mkdirSync(join(root, "docs/releases"), { recursive: true });
  writeFileSync(join(root, "src/desktop/tauri/tauri.conf.json"), JSON.stringify({ version: "0.2.12" }));
  writeFileSync(join(root, "docs/releases/v0.2.12.md"), "Fixture release notes");
  writeFileSync(join(nsis, "fly-island_0.2.12_x64-setup.exe"), "fixture exe");
  writeFileSync(join(nsis, "fly-island_0.2.12_x64-setup.exe.sig"), `${nsisSignature}\n`);
  writeFileSync(join(msi, "fly-island_0.2.12_x64_en-US.msi"), "fixture msi");
  if (msiSignature) writeFileSync(join(msi, "fly-island_0.2.12_x64_en-US.msi.sig"), `${MSI_SIG}\n`);
  return { root, manifest: join(nsis, "latest.json") };
}

test("NSIS and MSI users receive the matching installer format and signature", () => {
  const { root, manifest } = fixture();
  const result = spawnSync(process.execPath, [script], { cwd: root, encoding: "utf8" });
  assert.equal(result.status, 0, result.stderr);
  const output = JSON.parse(readFileSync(manifest, "utf8"));
  assert.equal(output.version, "0.2.12");
  assert.equal(output.notes, "Fixture release notes");
  assert.equal(output.platforms["windows-x86_64-nsis"].signature, NSIS_SIG);
  assert.match(output.platforms["windows-x86_64-nsis"].url, /v0\.2\.12\/fly-island_0\.2\.12_x64-setup\.exe$/);
  assert.equal(output.platforms["windows-x86_64-msi"].signature, MSI_SIG);
  for (const entry of Object.values(output.platforms)) assert.equal(signedVersion(entry.signature), output.version);
  assert.match(output.platforms["windows-x86_64-msi"].url, /v0\.2\.12\/fly-island_0\.2\.12_x64_en-US\.msi$/);
  assert.deepEqual(output.platforms["windows-x86_64"], output.platforms["windows-x86_64-nsis"]);
});

test("an unsigned MSI stops manifest generation instead of redirecting MSI users to NSIS", () => {
  const { root, manifest } = fixture({ msiSignature: false });
  const result = spawnSync(process.execPath, [script], { cwd: root, encoding: "utf8" });
  assert.equal(result.status, 1);
  assert.match(result.stderr, /Missing signed MSI/);
  assert.equal(existsSync(manifest), false);
});

test("public download URLs must use HTTPS", () => {
  const { root, manifest } = fixture();
  const result = spawnSync(process.execPath, [script, "--base-url", "http://example.com"], { cwd: root, encoding: "utf8" });
  assert.equal(result.status, 1);
  assert.match(result.stderr, /valid HTTPS URL/);
  assert.equal(existsSync(manifest), false);
});

test("a signed macOS build adds the darwin entries and a missing signature stops the manifest", () => {
  const { root, manifest } = fixture();
  const mac = join(root, "mac");
  mkdirSync(mac, { recursive: true });
  writeFileSync(join(mac, "Fuyu_0.2.12_aarch64.app.tar.gz"), "fixture app");
  const unsigned = spawnSync(process.execPath, [script, "--mac-dir", mac], { cwd: root, encoding: "utf8" });
  assert.equal(unsigned.status, 1);
  assert.match(unsigned.stderr, /Missing Fuyu_0\.2\.12_aarch64\.app\.tar\.gz or its \.sig/);
  assert.equal(existsSync(manifest), false);

  writeFileSync(join(mac, "Fuyu_0.2.12_aarch64.app.tar.gz.sig"), `${MAC_SIG}\n`);
  const result = spawnSync(process.execPath, [script, "--mac-dir", mac], { cwd: root, encoding: "utf8" });
  assert.equal(result.status, 0, result.stderr);
  const output = JSON.parse(readFileSync(manifest, "utf8"));
  assert.equal(output.platforms["darwin-aarch64"].signature, MAC_SIG);
  assert.equal(signedVersion(output.platforms["darwin-aarch64"].signature), output.version);
  assert.match(output.platforms["darwin-aarch64"].url, /v0\.2\.12\/Fuyu_0\.2\.12_aarch64\.app\.tar\.gz$/);
  assert.deepEqual(output.platforms["darwin-aarch64-app"], output.platforms["darwin-aarch64"]);
});

test("without a macOS build the manifest keeps only the Windows entries", () => {
  const { root, manifest } = fixture();
  const result = spawnSync(process.execPath, [script], { cwd: root, encoding: "utf8" });
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(Object.keys(JSON.parse(readFileSync(manifest, "utf8")).platforms).sort(), ["windows-x86_64", "windows-x86_64-msi", "windows-x86_64-nsis"]);
});

test("latest.json is not written when a signature is unbound or bound to another version", () => {
  for (const [nsisSignature, why] of [
    [minisignSignature("timestamp:1\tfile:fly-island_0.2.12_x64-setup.exe"), /windows-x86_64 signature carries no signed version/],
    [signature("fly-island_0.2.12_x64-setup.exe", "0.2.11"), /windows-x86_64 signature is signed for version 0\.2\.11, not 0\.2\.12/],
  ]) {
    const { root, manifest } = fixture({ nsisSignature });
    const result = spawnSync(process.execPath, [script], { cwd: root, encoding: "utf8" });
    assert.equal(result.status, 1);
    assert.match(result.stderr, why);
    assert.equal(existsSync(manifest), false);
  }
});
