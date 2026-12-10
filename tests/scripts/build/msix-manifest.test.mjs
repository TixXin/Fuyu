import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { fillManifest, packageFileName, resolveIdentity, sdkVersionsNewestFirst, storeVersion, TEST_IDENTITY } from "../../../scripts/msix/manifest.mjs";
import { stageMsixFiles } from "../../../scripts/msix/package.mjs";

const REPO_TAURI = fileURLToPath(new URL("../../../src/desktop/tauri", import.meta.url));

test("store versions keep the fourth part at zero and refuse betas unless asked", () => {
  assert.equal(storeVersion("0.3.12"), "0.3.12.0");
  assert.throws(() => storeVersion("0.3.12-beta.1"), /prerelease/);
  assert.equal(storeVersion("0.3.12-beta.1", { allowPrerelease: true }), "0.3.12.0");
  assert.throws(() => storeVersion("1.70000.0"), /65535/);
  assert.throws(() => storeVersion("v1.2"), /Cannot turn/);
});

test("an empty store identity stops the build instead of packing placeholders", () => {
  assert.throws(() => resolveIdentity({ name: "", publisher: "", publisherDisplayName: "" }), /name, publisher, publisherDisplayName/);
  assert.throws(() => resolveIdentity({ name: "A.B", publisher: "E1F3", publisherDisplayName: "X" }), /CN=/);
  assert.deepEqual(resolveIdentity({}, { testIdentity: true }), { ...TEST_IDENTITY });
  const identity = resolveIdentity({ name: " TixXin.Fuyu ", publisher: "CN=ABC", publisherDisplayName: "TixXin" });
  assert.equal(identity.name, "TixXin.Fuyu");
  assert.equal(packageFileName(identity, "1.2.3.0"), "TixXin.Fuyu_1.2.3.0_x64.msix");
});

test("the shipped template fills every placeholder and escapes the publisher", () => {
  const template = readFileSync(new URL("../../../src/desktop/tauri/msix/AppxManifest.xml.in", import.meta.url), "utf8");
  const filled = fillManifest(template, { name: "TixXin.Fuyu", publisher: 'CN=A & "B"', publisherDisplayName: "<TixXin>" }, "1.2.3.0");
  assert.doesNotMatch(filled, /@[A-Z_]+@/);
  assert.match(filled, /Publisher="CN=A &amp; &quot;B&quot;"/);
  assert.match(filled, /<PublisherDisplayName>&lt;TixXin&gt;<\/PublisherDisplayName>/);
  assert.match(filled, /Version="1\.2\.3\.0"/);
  assert.match(filled, /<uap:Extension Category="windows\.protocol">[\s\S]*<uap:Protocol Name="fuyu">/);
  assert.throws(() => fillManifest("@UNKNOWN@", TEST_IDENTITY, "1.0.0.0"), /Unknown placeholder/);
});

test("the newest SDK is picked by number, not by text", () => {
  assert.deepEqual(sdkVersionsNewestFirst(["10.0.9200.0", "10.0.26100.0", "arm64", "10.0.22621.0"]), ["10.0.26100.0", "10.0.22621.0", "10.0.9200.0"]);
});

test("MSIX staging bundles v3 plugin resources, built-in plugins and the CLI beside fuyu.exe", () => {
  const root = mkdtempSync(path.join(tmpdir(), "fuyu-msix-stage-"));
  try {
    const tauriDir = path.join(root, "src", "desktop", "tauri");
    const exe = path.join(root, "fuyu.exe");
    const stage = path.join(root, "stage");
    writeFileSync(exe, "exe");
    mkdirSync(path.join(tauriDir, "target", "plugins-v3", "host"), { recursive: true });
    mkdirSync(path.join(tauriDir, "target", "plugins-v3", "builtins"), { recursive: true });
    mkdirSync(path.join(tauriDir, "target", "fuyu-cli"), { recursive: true });
    writeFileSync(path.join(tauriDir, "target", "plugins-v3", "host", "main.mjs"), "export {};\n");
    writeFileSync(path.join(tauriDir, "target", "plugins-v3", "builtins", "builtins.json"), "[]\n");
    writeFileSync(path.join(tauriDir, "target", "fuyu-cli", "fuyu.exe"), "cli");

    stageMsixFiles({
      exe,
      msixDir: path.join(REPO_TAURI, "msix"),
      iconsDir: path.join(REPO_TAURI, "icons"),
      tauriDir,
      stage,
      identity: TEST_IDENTITY,
      version: "0.3.16.0",
    });

    assert.equal(existsSync(path.join(stage, "fuyu.exe")), true);
    assert.equal(existsSync(path.join(stage, "AppxManifest.xml")), true);
    assert.equal(existsSync(path.join(stage, "plugins-v3", "host", "main.mjs")), true);
    assert.equal(existsSync(path.join(stage, "plugins-v3", "builtins", "builtins.json")), true);
    assert.equal(existsSync(path.join(stage, "bin", "fuyu.exe")), true);

    rmSync(path.join(tauriDir, "target", "fuyu-cli", "fuyu.exe"));
    assert.throws(
      () => stageMsixFiles({ exe, msixDir: path.join(REPO_TAURI, "msix"), iconsDir: path.join(REPO_TAURI, "icons"), tauriDir, stage, identity: TEST_IDENTITY, version: "0.3.16.0" }),
      /Missing MSIX bundled resource/,
    );
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
