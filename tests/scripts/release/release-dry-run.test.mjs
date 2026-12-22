import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { parseReleaseTag, sha256File, validateReleaseConfig, verifyDryRunArtifacts } from "../../../scripts/release/dry-run-check.mjs";
import { msiNames } from "../../../scripts/release/msi-version.mjs";
import { portableName } from "../../../scripts/release/portable-zip.mjs";

const ROOT = fileURLToPath(new URL("../../..", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-release-dry-run-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function stageUnsignedOut(dir, version) {
  mkdirSync(join(dir, "bundle", "nsis"), { recursive: true });
  mkdirSync(join(dir, "bundle", "msi"), { recursive: true });
  mkdirSync(join(dir, "bundle", "portable"), { recursive: true });
  const msiSuffix = msiNames(version)[0];
  writeFileSync(join(dir, "fuyu.exe"), "fake-exe-payload");
  writeFileSync(join(dir, "bundle", "nsis", `Fuyu_${version}_x64-setup.exe`), "fake-nsis-payload");
  writeFileSync(join(dir, "bundle", "msi", `Fuyu${msiSuffix}`), "fake-msi-payload");
  writeFileSync(join(dir, "bundle", "portable", portableName(version)), "fake-portable-zip");
}

test("parseReleaseTag accepts stable and prerelease tags and rejects malformed or unsafe values", () => {
  assert.deepEqual(parseReleaseTag("v0.3.16"), { tag: "v0.3.16", version: "0.3.16" });
  assert.deepEqual(parseReleaseTag("v0.3.16-beta.8"), { tag: "v0.3.16-beta.8", version: "0.3.16-beta.8" });
  assert.deepEqual(parseReleaseTag(" v1.2.0-rc.1 "), { tag: "v1.2.0-rc.1", version: "1.2.0-rc.1" });
  for (const bad of ["", "0.3.16", "v0.3", "v0.3.16-beta", "v0.3.16; rm -rf /", "v0.3.16\nfoo"]) {
    assert.throws(() => parseReleaseTag(bad), /Invalid release tag/);
  }
});

test("validateReleaseConfig checks tag-to-config version parity and updater pubkey presence", () => {
  const validConfig = { version: "0.3.16-beta.8", plugins: { updater: { pubkey: "pubkey-base64" } } };
  assert.deepEqual(validateReleaseConfig("v0.3.16-beta.8", validConfig), {
    tag: "v0.3.16-beta.8",
    version: "0.3.16-beta.8",
  });
  assert.throws(
    () => validateReleaseConfig("v0.3.16-beta.9", validConfig),
    /expects version 0\.3\.16-beta\.9, but tauri\.conf\.json has 0\.3\.16-beta\.8/,
  );
  assert.throws(
    () => validateReleaseConfig("v0.3.16-beta.8", { version: "0.3.16-beta.8", plugins: { updater: { pubkey: "  " } } }),
    /missing plugins\.updater\.pubkey/,
  );
});

test("verifyDryRunArtifacts writes SHA256SUMS for complete unsigned output and rejects missing files or stray .sig files", () => {
  const version = "0.3.16-beta.8";
  const goodDir = join(scratch, "good");
  stageUnsignedOut(goodDir, version);

  const { verified, sumsPath } = verifyDryRunArtifacts(goodDir, version);
  assert.equal(verified.length, 4);
  const sums = readFileSync(sumsPath, "utf8");
  for (const item of verified) {
    assert.equal(item.sha256, sha256File(item.path));
    assert.ok(sums.includes(`${item.sha256}  ${item.relativePath}`));
  }

  const withSigDir = join(scratch, "with-sig");
  stageUnsignedOut(withSigDir, version);
  writeFileSync(join(withSigDir, "bundle", "nsis", `Fuyu_${version}_x64-setup.exe.sig`), "stray");
  assert.throws(() => verifyDryRunArtifacts(withSigDir, version), /must not contain updater \.sig files/);

  const missingDir = join(scratch, "missing");
  stageUnsignedOut(missingDir, version);
  rmSync(join(missingDir, "fuyu.exe"));
  assert.throws(() => verifyDryRunArtifacts(missingDir, version), /Missing required dry-run artifact/);
});

test("Windows dry-run workflow is manual-only, least-privilege, injection-safe, and reserves SignPath steps", () => {
  const yml = readFileSync(join(ROOT, ".github/workflows/release-windows-dry-run.yml"), "utf8");
  assert.match(yml, /^name:\s+Release Windows dry-run/m);
  assert.match(yml, /^\s*workflow_dispatch:/m);
  assert.doesNotMatch(yml, /^\s*(push|pull_request|pull_request_target):/m);
  assert.match(yml, /permissions:\r?\n\s+contents:\s+read/);
  assert.doesNotMatch(yml, /:\s+write\b/);
  assert.match(yml, /scripts\/release\/dry-run-check\.mjs validate-tag/);
  assert.match(yml, /scripts\/release\/windows-build\.mjs config/);
  assert.match(yml, /scripts\/release\/windows-build\.mjs collect/);
  assert.match(yml, /scripts\/release\/dry-run-check\.mjs verify out/);
  assert.match(yml, /Get-AuthenticodeSignature/);
  assert.match(yml, /actions\/upload-artifact@[0-9a-f]{40}\b/);
  assert.match(yml, /signpath_and_updater_manifest:/);
  assert.match(yml, /^\s+if:\s+false$/m);
  assert.match(yml, /make-latest-json\.mjs/);

  const runLines = yml.split(/\r?\n/).filter((line) => /^\s*run:/.test(line));
  for (const line of runLines) {
    assert.doesNotMatch(line, /\$\{\{\s*inputs\./, `workflow run line must pass inputs through env: ${line}`);
  }
});

test("CODE_SIGNING_POLICY.md covers SignPath Foundation requirements and is linked from both READMEs", () => {
  const policy = readFileSync(join(ROOT, "docs", "CODE_SIGNING_POLICY.md"), "utf8");
  assert.match(policy, /Free code signing provided by \[SignPath\.io\]/);
  assert.match(policy, /SignPath Foundation/);
  assert.match(policy, /Authors \/ Committers/);
  assert.match(policy, /Reviewers/);
  assert.match(policy, /Approvers/);
  assert.match(policy, /MFA/);
  assert.match(policy, /Privacy Policy & Network Activity Disclosure/);
  assert.match(policy, /latest\.json/);

  const zhReadme = readFileSync(join(ROOT, "README.md"), "utf8");
  const enReadme = readFileSync(join(ROOT, "docs/readme/README.en.md"), "utf8");
  assert.match(zhReadme, /\(docs\/CODE_SIGNING_POLICY\.md\)/);
  assert.match(enReadme, /\(\.\.\/CODE_SIGNING_POLICY\.md\)/);
});
