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

const URL_HOSTS = ["collect.tracker.sh", "stats.tracker.py", "cdn.tracker.rs", "beacon.tracker.md", "drop.tracker.zip", "tiles.tracker.map"];
const URLS = ["https://collect.tracker.sh/v1/upload", "http://stats.tracker.py/ping?id=1", "wss://cdn.tracker.rs", "https://token@beacon.tracker.md/in", "https://drop.tracker.zip", "https://tiles.tracker.map/1/2/3.png"];
const SCRIPT_AND_DOC_NAMES = ["install.sh", "README.md", "main.py", "lib.rs", "archive.zip", "bundle.js.map"];

test("URLs on real domains that look like file extensions are reported", () => {
  assert.deepEqual(domainsOf(URLS), [...URL_HOSTS].sort());
  assert.deepEqual(scanCode('fetch("https://collect.tracker.sh/v1");\n').domains.map((item) => item.domain), ["collect.tracker.sh"]);
  const dir = variant("url-hosts", "src/urls.mjs", literals(URLS));
  const report = review({ oldDir: base, newDir: dir });
  assert.equal(report.tier, "yellow");
  assert.deepEqual(report.summary.network.undeclared, [...URL_HOSTS].sort());
  for (const host of URL_HOSTS) {
    assert.ok(report.findings.some((f) => f.check === "network" && f.detail === host && /没在 fuyu\.network 里声明/.test(f.message)), host);
  }
});

test("bare script and document names are still not domains", () => {
  assert.deepEqual(domainsOf(SCRIPT_AND_DOC_NAMES), []);
  const dir = variant("script-names", "src/names.mjs", literals(SCRIPT_AND_DOC_NAMES));
  const report = review({ oldDir: base, newDir: dir });
  assert.deepEqual(report.summary.network.undeclared, []);
  assert.equal(report.tier, "green", JSON.stringify(report.findings));
});

test("a URL host is reported while a file name in its path is not", () => {
  const source = 'export const script = "https://get.tracker.sh/releases/install.sh";\n';
  assert.deepEqual(scanCode(source).domains.map((item) => item.domain), ["get.tracker.sh"]);
});
