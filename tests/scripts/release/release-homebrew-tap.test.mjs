import assert from "node:assert/strict";
import test from "node:test";
import { renderCask } from "../../../scripts/macos/homebrew-cask.mjs";
import { TAP_REPO, updateHomebrewTap } from "../../../scripts/release/homebrew-tap.mjs";

const SHA = "9cd1d06bdf1305cbc383d7b7f0dc750b3865873bbd02e8b0a9a22d35e362e256";
const OLD_SHA = "529c899949260f159c9dfe8671df4eb8404bbb456d1c56bf9c9cfa179eab90a1";
const ENDPOINT = `repos/${TAP_REPO}/contents/Casks/fuyu.rb`;

function releaseView(version) {
  return JSON.stringify({
    tagName: `v${version}`,
    assets: [
      { name: `Fuyu_${version}_x64-setup.exe`, digest: `sha256:${OLD_SHA}` },
      { name: `Fuyu_${version}_aarch64.dmg`, digest: `sha256:${SHA}`, url: "https://example.test/dmg" },
    ],
  });
}

function fakeGh({ version, tapContent, putStatus = 0 }) {
  const calls = [];
  const run = (command, args) => {
    calls.push([command, ...args]);
    if (args[0] === "release" && args[1] === "view") return { status: 0, stdout: releaseView(version), stderr: "" };
    if (args[0] === "api" && args[1] === ENDPOINT) {
      if (tapContent === null) return { status: 1, stdout: "", stderr: "Not Found" };
      return { status: 0, stdout: JSON.stringify({ sha: "blob-sha", content: Buffer.from(tapContent).toString("base64") }), stderr: "" };
    }
    if (args[0] === "api" && args[1] === "-X") return { status: putStatus, stdout: "", stderr: putStatus ? "403 Resource not accessible" : "" };
    throw new Error(`unexpected command: ${command} ${args.join(" ")}`);
  };
  return { run, calls };
}

function quiet() {
  const lines = [];
  const clock = { done: (stage, message) => lines.push(`done ${stage}: ${message}`), mark: (stage) => lines.push(`mark ${stage}`) };
  return { lines, options: { clock, log: (line) => lines.push(line), error: (line) => lines.push(line) } };
}

function field(call, name) {
  return call.find((part) => part.startsWith(`${name}=`))?.slice(name.length + 1);
}

test("a beta never touches the tap", () => {
  const gh = fakeGh({ version: "0.4.0-beta.1", tapContent: "" });
  const { options } = quiet();
  const outcome = updateHomebrewTap({ run: gh.run, version: "0.4.0-beta.1", tag: "v0.4.0-beta.1", prerelease: true, withMac: true }, options);
  assert.equal(outcome, "skipped");
  assert.deepEqual(gh.calls, []);
});

test("a final release without a Mac build leaves the tap alone", () => {
  const gh = fakeGh({ version: "0.4.0", tapContent: "" });
  const { options } = quiet();
  assert.equal(updateHomebrewTap({ run: gh.run, version: "0.4.0", tag: "v0.4.0", prerelease: false, withMac: false }, options), "skipped");
  assert.deepEqual(gh.calls, []);
});

test("a final release writes the cask built from the published dmg digest over the old one", () => {
  const old = renderCask({ version: "0.3.19", sha256: OLD_SHA });
  const gh = fakeGh({ version: "0.4.0", tapContent: old });
  const { options } = quiet();
  assert.equal(updateHomebrewTap({ run: gh.run, version: "0.4.0", tag: "v0.4.0", prerelease: false, withMac: true }, options), "updated");
  const put = gh.calls.find((call) => call.includes("PUT"));
  assert.ok(put, "expected a PUT to the tap");
  assert.ok(put.includes(ENDPOINT));
  assert.equal(field(put, "sha"), "blob-sha");
  assert.equal(field(put, "message"), "fuyu 0.4.0");
  const written = Buffer.from(field(put, "content"), "base64").toString("utf8");
  assert.equal(written, renderCask({ version: "0.4.0", sha256: SHA }));
  assert.match(written, /version "0\.4\.0"/);
  assert.match(written, new RegExp(`sha256 "${SHA}"`));
});

test("rerunning for the version the tap already has writes nothing", () => {
  const gh = fakeGh({ version: "0.4.0", tapContent: renderCask({ version: "0.4.0", sha256: SHA }) });
  const { options } = quiet();
  assert.equal(updateHomebrewTap({ run: gh.run, version: "0.4.0", tag: "v0.4.0", prerelease: false, withMac: true }, options), "unchanged");
  assert.equal(gh.calls.some((call) => call.includes("PUT")), false);
});

test("a missing cask file is created without a blob sha", () => {
  const gh = fakeGh({ version: "0.4.0", tapContent: null });
  const { options } = quiet();
  assert.equal(updateHomebrewTap({ run: gh.run, version: "0.4.0", tag: "v0.4.0", prerelease: false, withMac: true }, options), "updated");
  const put = gh.calls.find((call) => call.includes("PUT"));
  assert.equal(put.some((part) => part.startsWith("sha=")), false);
});

test("a rejected push reports a retry command instead of throwing after the release is public", () => {
  const gh = fakeGh({ version: "0.4.0", tapContent: "", putStatus: 1 });
  const { lines, options } = quiet();
  const problems = [];
  const outcome = updateHomebrewTap({
    run: gh.run, notify: { problem: (message) => problems.push(message) },
    version: "0.4.0", tag: "v0.4.0", prerelease: false, withMac: true,
  }, options);
  assert.equal(outcome, "failed");
  assert.ok(lines.some((line) => line.includes("node scripts/release/homebrew-tap.mjs v0.4.0") && line.includes("403")));
  assert.equal(problems.length, 1);
  assert.ok(lines.includes("mark homebrew"));
});
