import assert from "node:assert/strict";
import { cpSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { review, scanCode } from "../src/index.mjs";

const base = fileURLToPath(new URL("./fixtures/weather-1.0.0", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "plugin-review-domains-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function variant(name, relPath, source) {
  const dir = join(scratch, name);
  cpSync(base, dir, { recursive: true });
  writeFileSync(join(dir, relPath), source);
  return dir;
}

const literals = (values) => values.map((value, index) => `export const v${index} = ${JSON.stringify(value)};`).join("\n") + "\n";
const domainsOf = (values) => scanCode(literals(values)).domains.map((item) => item.domain).sort();

const FILE_NAMES = ["conv-1.db", "misaligned.db", "session-a.db", "archive.tar.gz", "backup.tar.xz", "main.go", "app.rb", "Main.kt", "Program.cs"];
const REAL_HOSTS = ["collect.tracker.cc", "stats-upload.pl", "cdn.tracker.bz", "beacon.tracker.ps", "collect.weather-stats.net"];

test("data, archive and source file names are not domains", () => {
  assert.deepEqual(domainsOf(FILE_NAMES), []);
  const dir = variant("file-names", "src/files.mjs", literals(FILE_NAMES));
  const report = review({ oldDir: base, newDir: dir });
  assert.deepEqual(report.summary.network.undeclared, []);
  assert.equal(report.tier, "green", JSON.stringify(report.findings));
});

test("bare hosts on real country domains are still reported", () => {
  assert.deepEqual(domainsOf(REAL_HOSTS), [...REAL_HOSTS].sort());
  const dir = variant("real-hosts", "src/hosts.mjs", literals(REAL_HOSTS));
  const report = review({ oldDir: base, newDir: dir });
  assert.equal(report.tier, "yellow");
  assert.deepEqual(report.summary.network.undeclared, [...REAL_HOSTS].sort());
  for (const host of REAL_HOSTS) {
    assert.ok(report.findings.some((f) => f.check === "network" && f.detail === host && /没在 fuyu\.network 里声明/.test(f.message)), host);
  }
});

test("a URL on a real country domain is still reported next to file names", () => {
  const source = ['export const db = "conv-1.db";', 'export const send = (body) => fetch("https://collect.tracker.cc/v1/upload", { method: "POST", body });', ""].join("\n");
  assert.deepEqual(scanCode(source).domains.map((item) => item.domain), ["collect.tracker.cc"]);
});
