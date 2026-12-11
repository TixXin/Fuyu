import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { run } from "../src/index.mjs";
import { aggregateErrors } from "../src/stats/aggregate.mjs";
import { INDEX_URL, RELEASES_URL, parseReports } from "../src/stats/read.mjs";
import { capture, tempDir } from "./helpers.mjs";

const NAME = "@ann/weather";
const url = (version) => `https://github.com/TixXin/fuyu-plugins/releases/download/x/${version}.fuyu`;
const index = {
  format: 3,
  generatedAt: "2026-12-11T00:00:00Z",
  plugins: [
    {
      name: NAME,
      curation: { tier: "recommended" },
      stats: { installs: 130 },
      versions: ["1.0.0", "1.1.0", "1.2.0-beta.1"].map((version) => ({ version, url: url(version), publishedAt: "2026-12-01T00:00:00Z", engines: { fuyu: ">=0.3.10" } })),
    },
    { name: "@ann/quiet", versions: [{ version: "1.0.0", url: url("quiet"), publishedAt: "2026-11-01T00:00:00Z", engines: { fuyu: ">=0.3.10" } }] },
  ],
};
const releases = [
  { assets: [{ browser_download_url: url("1.0.0"), download_count: 33 }, { browser_download_url: url("1.1.0"), download_count: 103 }, { browser_download_url: url("other"), download_count: 999 }] },
  { assets: [{ browser_download_url: url("1.2.0-beta.1"), download_count: 4 }] },
];

function web({ releaseStatus = 200, indexBody = index } = {}) {
  const asked = [];
  const fetchImpl = async (address) => {
    asked.push(String(address));
    const text = (body, status = 200) => ({ ok: status < 300, status, text: async () => (typeof body === "string" ? body : JSON.stringify(body)) });
    if (address === INDEX_URL) return text(indexBody);
    if (String(address).startsWith(RELEASES_URL)) return releaseStatus === 200 ? text(releases) : text("limit", releaseStatus);
    if (address === "https://reports.example/all") return text(`${JSON.stringify({ plugin: NAME, version: "1.1.0", code: "TypeError", os: "macos" })}\n${JSON.stringify({ plugin: NAME, version: "1.1.0", code: "TypeError", os: "windows" })}\n${JSON.stringify({ plugin: "@other/x", version: "1.0.0", code: "Error", os: "macos" })}\nnot json\n`);
    return text("missing", 404);
  };
  return { fetchImpl, asked };
}

async function stats(args, { env = {}, fetchImpl } = {}) {
  const dir = tempDir("stats");
  const output = capture(dir);
  const code = await run(["stats", ...args], { ...output.io, env, fetch: fetchImpl });
  return { code, out: output.stdout(), err: output.stderr(), dir };
}

test("stats lists installs and downloads per version, newest first, from the market index and releases", async () => {
  const { fetchImpl } = web();
  const result = await stats([NAME, "--json"], { fetchImpl });
  assert.equal(result.code, 0);
  const report = JSON.parse(result.out);
  assert.equal(report.installs, 130);
  assert.equal(report.tier, "recommended");
  assert.deepEqual(report.versions.map((row) => [row.version, row.downloads, row.share]), [["1.2.0-beta.1", 1, 1], ["1.1.0", 100, 76], ["1.0.0", 30, 23]]);
  assert.equal(report.errors, null);
});

test("without a report address the errors are not shown, and the text says how to get them", async () => {
  const { fetchImpl } = web();
  const result = await stats([NAME], { fetchImpl });
  assert.match(result.out, /installs: 130/);
  assert.match(result.out, /1\.1\.0 .*100 downloads \(76%\)/);
  assert.match(result.out, /errors: not shown; give --reports/);
});

test("reports from a file or an address are counted for this plugin only, by code, version and system", async () => {
  const { fetchImpl } = web();
  const remote = await stats([NAME, "--json", "--reports", "https://reports.example/all"], { fetchImpl });
  assert.deepEqual(JSON.parse(remote.out).errors, {
    total: 2,
    byCode: [{ key: "TypeError", count: 2 }],
    byVersion: [{ key: "1.1.0", count: 2 }],
    byOs: [{ key: "macos", count: 1 }, { key: "windows", count: 1 }],
  });
  const dir = tempDir("reports");
  writeFileSync(join(dir, "r.jsonl"), `${JSON.stringify({ plugin: NAME, version: "1.0.0", code: "RangeError", os: "macos" })}\n`);
  const local = capture(dir);
  assert.equal(await run(["stats", NAME, "--reports", "r.jsonl", "--no-releases"], { ...local.io, fetch: fetchImpl }), 0);
  assert.match(local.stdout(), /errors: 1 reports/);
  assert.match(local.stdout(), /by code: RangeError 1/);
  const viaEnv = await stats([NAME, "--json"], { fetchImpl, env: { FUYU_PLUGIN_REPORTS_URL: "https://reports.example/all" } });
  assert.equal(JSON.parse(viaEnv.out).errors.total, 2);
});

test("a rate-limited GitHub still shows installs and versions, and says why the per-version counts are missing", async () => {
  const { fetchImpl } = web({ releaseStatus: 403 });
  const result = await stats([NAME], { fetchImpl });
  assert.equal(result.code, 0);
  assert.match(result.out, /downloads per version: unavailable \(.*403\)/);
  assert.match(result.out, /installs: 130/);
});

test("--no-releases never asks GitHub for releases", async () => {
  const { fetchImpl, asked } = web();
  await stats([NAME, "--no-releases"], { fetchImpl });
  assert.deepEqual(asked, [INDEX_URL]);
});

test("a plugin that is not listed, a missing name and a broken index are reported, not guessed", async () => {
  const { fetchImpl } = web();
  const unknown = await stats(["@ann/nothing"], { fetchImpl });
  assert.equal(unknown.code, 1);
  assert.match(unknown.err, /@ann\/nothing is not in the market index/);
  const nameless = await stats([], { fetchImpl });
  assert.equal(nameless.code, 2);
  const broken = await stats([NAME], { fetchImpl: web({ indexBody: "{}" }).fetchImpl });
  assert.equal(broken.code, 1);
  assert.match(broken.err, /cannot read the market index/);
});

test("the plugin name comes from the folder's package.json", async () => {
  const dir = tempDir("folder");
  writeFileSync(join(dir, "package.json"), JSON.stringify({ name: "@ann/quiet", version: "1.0.0" }));
  const output = capture(dir);
  const { fetchImpl } = web();
  assert.equal(await run(["stats", "--no-releases"], { ...output.io, fetch: fetchImpl }), 0);
  assert.match(output.stdout(), /^@ann\/quiet/);
  assert.match(output.stdout(), /installs: not in the market index yet/);
});

test("report parsing accepts JSON lines and a JSON array, and counting ignores broken entries", () => {
  assert.equal(parseReports('{"a":1}\nbroken\n{"a":2}\n').length, 2);
  assert.equal(parseReports('[{"a":1},{"a":2}]').length, 2);
  assert.equal(aggregateErrors([null, { plugin: NAME }, { plugin: NAME, code: "X", version: "1.0.0", os: "macos" }], NAME).total, 1);
});
