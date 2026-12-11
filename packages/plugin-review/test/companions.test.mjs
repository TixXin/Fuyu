import assert from "node:assert/strict";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { renderMarkdown, review } from "../src/index.mjs";

const base = fileURLToPath(new URL("./fixtures/weather-1.0.0", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "plugin-review-companions-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
const HASH = "d".repeat(64);
const SOURCE = "https://github.com/someone/fuyu-weather/releases/download/bin-1/";
let next = 0;

function version(fuyu, files = {}) {
  const dir = join(scratch, String(++next));
  cpSync(base, dir, { recursive: true });
  const pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  Object.assign(pkg.fuyu, fuyu);
  writeFileSync(join(dir, "package.json"), JSON.stringify(pkg, null, 2));
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(join(dir, ...path.split("/").slice(0, -1)), { recursive: true });
    writeFileSync(join(dir, ...path.split("/")), text);
  }
  return dir;
}

const ffmpeg = (sha256 = HASH) => ({ ffmpeg: { source: SOURCE, license: "GPL-3.0-or-later", targets: { "win32-x64": { file: "ffmpeg.zip", sha256, path: "ffmpeg.exe" } } } });
const companionFindings = (report) => report.findings.filter((finding) => /伴生程序|Python/.test(finding.message)).map((finding) => [finding.tier, finding.message]);

test("a new companion binary is yellow and listed with its license, targets and hash", () => {
  const report = review({ oldDir: version({}), newDir: version({ binaries: ffmpeg() }) });
  assert.equal(report.tier, "yellow");
  assert.deepEqual(companionFindings(report), [["yellow", "fuyu.binaries 新增的伴生程序：核对来源证明和构建它的工作流"]]);
  assert.match(report.findings.find((finding) => /伴生程序/.test(finding.message)).detail, /ffmpeg（GPL-3\.0-or-later，https:.*）：win32-x64 ffmpeg\.zip#ffmpeg\.exe dddddddddddd/);
  assert.deepEqual(report.summary.companions.binaries.map((item) => item.name), ["ffmpeg"]);
  assert.match(renderMarkdown(report), /\| 伴生程序 \| `ffmpeg`（GPL-3\.0-or-later，win32-x64） \|/);
});

test("the same binary again is quiet, and a new hash for a platform is yellow again", () => {
  const before = version({ binaries: ffmpeg() });
  assert.deepEqual(companionFindings(review({ oldDir: before, newDir: version({ binaries: ffmpeg() }) })), []);
  assert.deepEqual(companionFindings(review({ oldDir: before, newDir: version({ binaries: ffmpeg("e".repeat(64)) }) })), [["yellow", "fuyu.binaries 的伴生程序换了来源、许可证或某个平台的文件"]]);
});

test("a Python runtime and later changes to its requirements are yellow", () => {
  const runtimes = { python: { version: ">=3.11", requirements: "python/requirements.txt" } };
  const first = version({ runtimes }, { "python/requirements.txt": `a==1 --hash=sha256:${HASH}\n` });
  assert.deepEqual(companionFindings(review({ oldDir: version({}), newDir: first })), [["yellow", "声明了 Python 运行时：读插件自带的 Python 代码和锁定的依赖"]]);
  const same = version({ runtimes }, { "python/requirements.txt": `a==1 --hash=sha256:${HASH}\r\n` });
  assert.deepEqual(companionFindings(review({ oldDir: first, newDir: same })), []);
  const bumped = version({ runtimes }, { "python/requirements.txt": `a==2 --hash=sha256:${HASH}\n` });
  assert.deepEqual(companionFindings(review({ oldDir: first, newDir: bumped })), [["yellow", "Python 依赖变了"]]);
});
