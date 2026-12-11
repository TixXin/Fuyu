import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { checkProcess } from "../../../packages/plugin-cli/src/processCheck.mjs";

const HASH = "c".repeat(64);
const scratch = mkdtempSync(join(tmpdir(), "plugin-cli-process-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
let next = 0;

function plugin({ host = "", app = {}, files = {} }) {
  const dir = join(scratch, String(++next));
  mkdirSync(join(dir, "src"), { recursive: true });
  writeFileSync(join(dir, "src", "host.ts"), host);
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(join(dir, ...path.split("/").slice(0, -1)), { recursive: true });
    writeFileSync(join(dir, ...path.split("/")), text);
  }
  return { dir, pkg: { name: "@someone/convert", fuyu: app } };
}

const codes = ({ errors, warnings }) => ({ errors: errors.map((issue) => issue.code).sort(), warnings: warnings.map((issue) => issue.code) });
const BINARIES = { ffmpeg: { source: "https://github.com/someone/convert/releases/download/v1/", license: "GPL-3.0-or-later", targets: { "linux-x64": { file: "ffmpeg", sha256: HASH } } } };
const RUN = 'export async function apply(ctx) { await ctx.process.run("ffmpeg", ["-version"]); }';

test("a plugin that declares, injects and runs its binary passes", () => {
  const { dir, pkg } = plugin({ host: RUN, app: { binaries: BINARIES, experimental: ["process"], inject: { required: ["process"] } } });
  assert.deepEqual(codes(checkProcess(dir, pkg, "fuyu")), { errors: [], warnings: [] });
});

test("using ctx.process needs the experimental flag, the injection and a declaration", () => {
  const { dir, pkg } = plugin({ host: RUN, app: {} });
  assert.deepEqual(codes(checkProcess(dir, pkg, "fuyu")), { errors: ["process-experimental", "process-inject", "process-undeclared"], warnings: [] });
});

test("a declaration nothing runs is a warning, and still needs the experimental flag", () => {
  const { dir, pkg } = plugin({ host: "export function apply() {}", app: { binaries: BINARIES } });
  assert.deepEqual(codes(checkProcess(dir, pkg, "fuyu")), { errors: ["process-experimental"], warnings: ["process-unused"] });
});

test("Node's own process object does not count as ctx.process", () => {
  const { dir, pkg } = plugin({ host: "export function apply() { return process.platform + process.env.HOME; }" });
  assert.deepEqual(codes(checkProcess(dir, pkg, "fuyu")), { errors: [], warnings: [] });
});

test("the Python requirements file must exist and hash every package", () => {
  const app = { runtimes: { python: { version: ">=3.11", requirements: "python/requirements.txt" } }, experimental: ["process"], inject: { required: ["process"] } };
  const missing = plugin({ host: 'export async function apply(ctx) { await ctx.process.run("python", ["-V"]); }', app });
  const found = checkProcess(missing.dir, missing.pkg, "fuyu");
  assert.deepEqual(codes(found), { errors: ["runtime-requirements"], warnings: [] });
  const loose = plugin({ host: 'export async function apply(ctx) { await ctx.process.run("python", ["-V"]); }', app, files: { "python/requirements.txt": `pillow==10.4.0 --hash=sha256:${HASH}\nrequests\n` } });
  const problems = checkProcess(loose.dir, loose.pkg, "fuyu").errors;
  assert.equal(problems.length, 1);
  assert.equal(problems[0].code, "runtime-requirements");
  assert.match(problems[0].message, /line 2/);
});
