import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import {
  extractFromReleaseJson,
  extractVersionFromLatestJson,
  normalizeSha256,
  normalizeVersion,
  parseSha256Sums,
  renderCask,
  resolveCaskMetadata,
  runCli,
} from "../../../scripts/macos/homebrew-cask.mjs";

const SAMPLE_SHA = "529c899949260f159c9dfe8671df4eb8404bbb456d1c56bf9c9cfa179eab90a1";

test("normalizeVersion strips leading v and rejects prereleases unless allowed", () => {
  assert.equal(normalizeVersion("v0.3.18"), "0.3.18");
  assert.equal(normalizeVersion("0.3.18"), "0.3.18");
  assert.throws(() => normalizeVersion("0.3.19-beta.4"), /prerelease/i);
  assert.equal(normalizeVersion("v0.3.19-beta.4", { allowPrerelease: true }), "0.3.19-beta.4");
  assert.throws(() => normalizeVersion("0.3.18; rm -rf /"), /Invalid version/);
});

test("extractVersionFromLatestJson requires a macOS darwin-aarch64 entry", () => {
  assert.equal(
    extractVersionFromLatestJson({
      version: "0.3.18",
      platforms: {
        "windows-x86_64": { url: "https://example.test/Fuyu_0.3.18_x64-setup.exe" },
        "darwin-aarch64": { url: "https://example.test/Fuyu_0.3.18_aarch64.app.tar.gz" },
      },
    }),
    "0.3.18",
  );
  assert.throws(
    () =>
      extractVersionFromLatestJson({
        version: "0.3.18",
        platforms: {
          "windows-x86_64": { url: "https://example.test/Fuyu_0.3.18_x64-setup.exe" },
        },
      }),
    /darwin-aarch64/,
  );
});

test("parseSha256Sums handles CRLF and binary marker prefixes", () => {
  const crlf = [
    "f37a1d4ebed3497aabc53cefa7e5cc7dd9fdec195e958c6fbe24b530d9548fb4  Fuyu_0.3.18_x64-setup.exe",
    `${SAMPLE_SHA.toUpperCase()} *Fuyu_0.3.18_aarch64.dmg`,
    "",
  ].join("\r\n");
  assert.equal(parseSha256Sums(crlf, "Fuyu_0.3.18_aarch64.dmg"), SAMPLE_SHA);
  assert.throws(() => parseSha256Sums(crlf, "Fuyu_0.3.19_aarch64.dmg"), /does not contain/);
});

test("extractFromReleaseJson reads tagName, dmg asset, and optional sha256 digest", () => {
  const withDigest = extractFromReleaseJson({
    tagName: "v0.3.18",
    assets: [
      {
        name: "Fuyu_0.3.18_aarch64.dmg",
        digest: `sha256:${SAMPLE_SHA}`,
        url: "https://github.com/TixXin/fuyu/releases/download/v0.3.18/Fuyu_0.3.18_aarch64.dmg",
      },
    ],
  });
  assert.equal(withDigest.version, "0.3.18");
  assert.equal(withDigest.sha256, SAMPLE_SHA);

  const withoutDigest = extractFromReleaseJson({
    tag_name: "v0.3.18",
    assets: [{ name: "Fuyu_0.3.18_aarch64.dmg" }],
  });
  assert.equal(withoutDigest.sha256, null);

  assert.throws(
    () => extractFromReleaseJson({ tagName: "v0.3.18", assets: [{ name: "Fuyu_0.3.18_x64-setup.exe" }] }),
    /Fuyu_0\.3\.18_aarch64\.dmg/,
  );
});

test("resolveCaskMetadata computes dmg SHA-256 and rejects mismatched sources", () => {
  const dir = mkdtempSync(path.join(os.tmpdir(), "fuyu-homebrew-cask-"));
  try {
    const dmgPath = path.join(dir, "Fuyu_0.3.18_aarch64.dmg");
    const dmgBytes = Buffer.from("fake notarized dmg payload");
    writeFileSync(dmgPath, dmgBytes);
    const expectedSha = createHash("sha256").update(dmgBytes).digest("hex");

    const latestPath = path.join(dir, "latest.json");
    writeFileSync(
      latestPath,
      JSON.stringify({
        version: "0.3.18",
        platforms: {
          "darwin-aarch64": { url: "https://github.com/TixXin/fuyu/releases/download/v0.3.18/Fuyu_0.3.18_aarch64.app.tar.gz" },
        },
      }),
    );

    const sumsPath = path.join(dir, "SHA256SUMS.txt");
    writeFileSync(sumsPath, `${expectedSha}  Fuyu_0.3.18_aarch64.dmg\n`);

    const resolved = resolveCaskMetadata({
      latestJsonPath: latestPath,
      dmgPath,
      sha256SumsPath: sumsPath,
    });
    assert.equal(resolved.version, "0.3.18");
    assert.equal(resolved.sha256, expectedSha);
    assert.equal(resolved.url, "https://github.com/TixXin/fuyu/releases/download/v0.3.18/Fuyu_0.3.18_aarch64.dmg");

    const wrongSumsPath = path.join(dir, "SHA256SUMS-bad.txt");
    writeFileSync(wrongSumsPath, `${"0".repeat(64)}  Fuyu_0.3.18_aarch64.dmg\n`);
    assert.throws(
      () => resolveCaskMetadata({ latestJsonPath: latestPath, dmgPath, sha256SumsPath: wrongSumsPath }),
      /Conflicting SHA-256/,
    );

    assert.throws(
      () => resolveCaskMetadata({ version: "0.3.19", latestJsonPath: latestPath, dmgPath }),
      /Conflicting version/,
    );
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("renderCask emits a valid Homebrew cask stanza layout", () => {
  const rb = renderCask({ version: "0.3.18", sha256: normalizeSha256(`sha256:${SAMPLE_SHA}`) });
  assert.match(rb, /^cask "fuyu" do\n/);
  assert.match(rb, /  version "0\.3\.18"\n/);
  assert.match(rb, new RegExp(`  sha256 "${SAMPLE_SHA}"\\n`));
  assert.match(rb, /verified: "github\.com\/TixXin\/fuyu\/"/);
  assert.match(rb, /  auto_updates true\n/);
  assert.match(rb, /  depends_on arch: :arm64\n/);
  assert.match(rb, /  depends_on macos: :sequoia\n/);
  assert.match(rb, /  app "Fuyu\.app"\n/);
  assert.match(rb, /  uninstall quit: "com\.tixxin\.fuyu"\n/);
  assert.match(rb, /  zap trash: \[/);
  assert.ok(rb.endsWith("end\n"));
});

test("runCli writes cask file and --check detects up-to-date vs stale output", () => {
  const dir = mkdtempSync(path.join(os.tmpdir(), "fuyu-homebrew-cli-"));
  try {
    const outPath = path.join(dir, "Casks", "fuyu.rb");
    const fakeFetch = () => ({
      releaseJson: {
        tagName: "v0.3.18",
        assets: [
          {
            name: "Fuyu_0.3.18_aarch64.dmg",
            digest: `sha256:${SAMPLE_SHA}`,
          },
        ],
      },
      sha256SumsText: `${SAMPLE_SHA}  Fuyu_0.3.18_aarch64.dmg\n`,
    });

    const written = runCli(["--from-release", "v0.3.18", "--out", outPath], { fetchReleaseInputs: fakeFetch });
    assert.equal(written.mode, "write");
    assert.equal(readFileSync(outPath, "utf8").replace(/\r\n/g, "\n"), written.content);

    const checked = runCli(["--from-release", "v0.3.18", "--out", outPath, "--check"], { fetchReleaseInputs: fakeFetch });
    assert.equal(checked.mode, "check");

    writeFileSync(outPath, written.content.replace("0.3.18", "0.3.17"), "utf8");
    assert.throws(
      () => runCli(["--from-release", "v0.3.18", "--out", outPath, "--check"], { fetchReleaseInputs: fakeFetch }),
      /out of date/,
    );
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
