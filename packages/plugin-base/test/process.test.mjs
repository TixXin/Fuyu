import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { gzipSync } from "node:zlib";
import { after, test } from "node:test";
import { binaryTarget, createZip } from "@fuyu/plugin-manifest";
import { startHost } from "@fuyu/plugin-base/host";
import { tarEntry, zipEntry } from "../src/app/process/archive.mjs";
import { argsShape } from "../src/app/process/process.mjs";
import { checkArgs, checkOptions, runProgram } from "../src/app/process/run.mjs";
import { BinaryStore, RETRY_AFTER_MS } from "../src/app/process/store.mjs";
import { workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of [...cleanup].reverse()) await step();
});

const sha = (data) => createHash("sha256").update(data).digest("hex");
const SOURCE = "https://github.com/ann/plugin/releases/download/v1/";

function scratch() {
  const dir = mkdtempSync(join(tmpdir(), "plugin-process-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

function serve(files) {
  const asked = [];
  const fetchImpl = async (url) => {
    asked.push(url);
    const body = files[url];
    return body ? new Response(body, { status: 200 }) : new Response("missing", { status: 404 });
  };
  return { asked, fetchImpl };
}

function tar(entries) {
  const blocks = [];
  for (const { path, data, type = "0" } of entries) {
    const header = Buffer.alloc(512);
    header.write(path, 0, "utf8");
    header.write("0000755\0", 100, "latin1");
    header.write(`${data.length.toString(8).padStart(11, "0")}\0`, 124, "latin1");
    header.write(type, 156, "latin1");
    header.write("ustar\0", 257, "latin1");
    blocks.push(header, data, Buffer.alloc((512 - (data.length % 512)) % 512));
  }
  return Buffer.concat([...blocks, Buffer.alloc(1024)]);
}

test("one entry comes out of a zip or a tar, and a missing one is null", () => {
  const tool = Buffer.from("tool bytes");
  const zip = createZip([{ path: "docs/readme.txt", data: Buffer.from("read me") }, { path: "bin/tool.exe", data: tool }]);
  assert.deepEqual(zipEntry(zip, "bin/tool.exe"), tool);
  assert.equal(zipEntry(zip, "bin/other.exe"), null);
  const long = `${"deep/".repeat(30)}tool`;
  const archive = tar([{ path: "././@LongLink", data: Buffer.from(`${long}\0`), type: "L" }, { path: "ignored", data: tool }, { path: "./bin/tool", data: Buffer.from("second") }]);
  assert.deepEqual(tarEntry(archive, long), tool);
  assert.deepEqual(tarEntry(archive, "bin/tool"), Buffer.from("second"));
  assert.equal(tarEntry(archive, "ignored"), null);
});

test("a binary is downloaded once, checked against its sha256 and shared by every plugin that declares it", async () => {
  const program = Buffer.from("#!/bin/sh\necho hi\n");
  const archive = gzipSync(tar([{ path: "pkg/bin/tool", data: program }]));
  const { asked, fetchImpl } = serve({ [`${SOURCE}tool.tar.gz`]: archive });
  const root = join(scratch(), "bin");
  const store = new BinaryStore({ root, fetchImpl, platform: "linux", arch: "x64" });
  const spec = { source: SOURCE, license: "MIT", targets: { "linux-x64": { file: "tool.tar.gz", sha256: sha(archive), path: "pkg/bin/tool" } } };
  assert.deepEqual(store.status("tool", spec), { state: "missing" });
  const [first, second] = await Promise.all([store.ensure("tool", spec), store.ensure("same-file-other-name", spec)]);
  assert.equal(first, join(root, sha(archive), "tool"));
  assert.equal(second, first);
  assert.deepEqual(readFileSync(first), program);
  assert.deepEqual(asked, [`${SOURCE}tool.tar.gz`]);
  assert.deepEqual(store.status("tool", spec), { state: "ready" });
  const info = JSON.parse(readFileSync(`${first}.fuyu.json`, "utf8"));
  assert.equal(info.programSha256, sha(program));
  assert.deepEqual(store.status("tool", { ...spec, targets: { "win32-x64": spec.targets["linux-x64"] } }), { state: "unsupported", reason: "no linux-x64 build is declared" });
});

test("a download whose hash does not match is thrown away and not retried for a minute", async () => {
  let now = 1_000;
  const { asked, fetchImpl } = serve({ [`${SOURCE}tool`]: Buffer.from("tampered") });
  const root = join(scratch(), "bin");
  const store = new BinaryStore({ root, fetchImpl, platform: "linux", arch: "x64", now: () => now });
  const spec = { source: SOURCE, license: "MIT", targets: { "linux-x64": { file: "tool", sha256: sha("the real one") } } };
  await assert.rejects(store.ensure("tool", spec), (error) => error.code === "binary-unavailable" && /sha256/.test(error.message));
  assert.equal(store.status("tool", spec).state, "failed");
  assert.deepEqual(existsSync(root) ? readdirSync(root) : [], [], "nothing is left behind");
  await assert.rejects(store.ensure("tool", spec), { code: "binary-unavailable" });
  assert.equal(asked.length, 1);
  now += RETRY_AFTER_MS;
  await assert.rejects(store.ensure("tool", spec), { code: "binary-unavailable" });
  assert.equal(asked.length, 2);
});

test("pruning keeps the binaries installed plugins declare and removes the rest", async () => {
  const one = Buffer.from("one");
  const two = Buffer.from("two");
  const { fetchImpl } = serve({ [`${SOURCE}one`]: one, [`${SOURCE}two`]: two });
  const root = join(scratch(), "bin");
  const store = new BinaryStore({ root, fetchImpl, platform: "linux", arch: "x64" });
  const spec = (file, data) => ({ source: SOURCE, license: "MIT", targets: { "linux-x64": { file, sha256: sha(data) } } });
  await store.ensure("one", spec("one", one));
  await store.ensure("two", spec("two", two));
  assert.deepEqual(store.prune([sha(one)]), [sha(two)]);
  assert.deepEqual(readdirSync(root), [sha(one)]);
});

test("arguments and options are checked before anything runs", () => {
  assert.deepEqual(checkArgs(undefined), []);
  assert.throws(() => checkArgs(["ok", 3]), { code: "bad-arguments" });
  assert.throws(() => checkArgs("-version"), { code: "bad-arguments" });
  assert.throws(() => checkOptions({ timeoutMs: 0 }), { code: "bad-arguments" });
  assert.throws(() => checkOptions({ env: { A: 1 } }), { code: "bad-arguments" });
  assert.equal(checkOptions({}).timeoutMs, 60_000);
  assert.equal(argsShape(["-i", "/Users/ann/clip.mov", "C:\\out\\a.mp4", "-y"]), "-i <path> <path> -y");
});

test("a program gets its arguments without a shell, its stdin and only the environment it is given", async () => {
  const script = 'let input = ""; process.stdin.on("data", (c) => (input += c)); process.stdin.on("end", () => { console.log(JSON.stringify({ args: process.argv.slice(1), input, secret: process.env.FUYU_SECRET ?? null, mine: process.env.MINE })); process.exit(3); });';
  const result = await runProgram(process.execPath, ["-e", script, "a b", "$(whoami)"], checkOptions({ stdin: "hello", env: { MINE: "yes" } }), { env: { ...process.env, FUYU_SECRET: "leak" } });
  assert.equal(result.code, 3);
  assert.deepEqual(JSON.parse(result.stdout), { args: ["a b", "$(whoami)"], input: "hello", secret: null, mine: "yes" });
  assert.equal(result.timedOut, false);
});

test("a program past its time or aborted is ended", async () => {
  const slow = await runProgram(process.execPath, ["-e", "setTimeout(() => {}, 60000)"], checkOptions({ timeoutMs: 200 }));
  assert.equal(slow.timedOut, true);
  const controller = new AbortController();
  const running = runProgram(process.execPath, ["-e", "setTimeout(() => {}, 60000)"], checkOptions({ signal: controller.signal }));
  setTimeout(() => controller.abort(), 100);
  const stopped = await running;
  assert.equal(stopped.aborted, true);
  assert.notEqual(stopped.code, 0);
});

function devPlugin(name, fuyu) {
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugin",
    engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": "转换", en: "Convert" }, description: { "zh-CN": "转换", en: "Convert" }, icon: "icon.png", categories: ["utilities"], host: "dist/host.js", ...fuyu },
  });
}

test("a development plugin runs its declared binary, the run is in its access record, and undeclared names are refused", async () => {
  const program = readFileSync(process.execPath);
  const target = binaryTarget();
  const file = basename(process.execPath).replace(/\.exe$/i, "");
  const { asked, fetchImpl } = serve({ [`${SOURCE}${file}`]: program });
  const binaries = { tool: { source: SOURCE, license: "MIT", targets: { [target]: { file, sha256: sha(program) } } } };
  const host = `export const inject = ["process"];
export function apply(ctx) {
  globalThis.processProbe = {
    run: (...args) => ctx.process.run(...args),
    status: (name) => ctx.process.status(name),
  };
}
`;
  const made = workspace({
    "data/plugins.yml": `- id: "@ann/convert"\n  source: dev\n  path: ../convert\n- id: "@ann/plain"\n  source: dev\n  path: ../plain\n`,
    "convert/package.json": devPlugin("@ann/convert", { experimental: ["process"], inject: { required: ["process"] }, binaries }),
    "convert/dist/host.js": host,
    "plain/package.json": devPlugin("@ann/plain", { binaries }),
    "plain/dist/host.js": 'export function apply(ctx) {\n  globalThis.plainProbe = () => ctx.process.run("tool", []);\n}\n',
  });
  cleanup.push(made.remove);
  const data = join(made.dir, "data");
  const started = await startHost({ dir: data, fetchImpl, accessSaveMs: 60_000 });
  cleanup.push(() => started.stop());
  await started.settle();
  const probe = globalThis.processProbe;
  const result = await probe.run("tool", ["-e", "console.log(process.argv.length)", "x"]);
  assert.equal(result.stdout.trim(), "2");
  assert.equal(result.code, 0);
  assert.deepEqual(probe.status("tool"), { state: "ready" });
  assert.equal(asked.length, 1, "the prefetch and the run share one download");
  assert.ok(existsSync(join(data, "bin", sha(program))));
  await assert.rejects(probe.run("ffmpeg", []), { code: "binary-undeclared" });
  await assert.rejects(probe.run("python", []), { code: "binary-undeclared" });
  await assert.rejects(globalThis.plainProbe(), { code: "experimental-required" });
  const access = started.access("@ann/convert");
  assert.deepEqual(access.kinds.programs.map((entry) => [entry.name, entry.detail]), [["bin:tool", ["-e console.log(process.argv.length) x"]]]);
  assert.equal(access.recording.programs, true);
});
