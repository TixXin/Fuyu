import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { binaryTarget } from "@fuyu/plugin-manifest";
import { PythonRuntimes, READY_MARK, UV } from "../src/app/process/python.mjs";

const cleanup = [];
after(() => {
  for (const step of cleanup) step();
});

function setup({ fail = null } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "plugin-python-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const root = join(dir, "plugin");
  mkdirSync(join(root, "python"), { recursive: true });
  const calls = [];
  const store = { ensure: async (name, spec) => (calls.push(["ensure", name, spec === UV]), "/bin/uv") };
  const run = async (file, args, options) => {
    calls.push([file, ...args.map((arg) => arg.replace(dir, "<dir>").replaceAll("\\", "/")), options.env.UV_PYTHON_PREFERENCE]);
    if (args[0] === "venv") mkdirSync(args[1], { recursive: true });
    return fail === args[0] ? { code: 2, stdout: "", stderr: "No interpreter found for Python >=3.99" } : { code: 0, stdout: "", stderr: "" };
  };
  const runtimes = new PythonRuntimes({ dir, store, platform: "linux", run });
  const meta = (requirements) => ({ root, declared: { runtimes: { python: { version: ">=3.11", ...(requirements ? { requirements } : {}) } } } });
  return { dir, root, calls, runtimes, meta };
}

test("uv pins a build for every target Fuyu supports", () => {
  assert.ok(binaryTarget() === null || UV.targets[binaryTarget()]);
  for (const item of Object.values(UV.targets)) assert.match(item.sha256, /^[0-9a-f]{64}$/);
});

test("a plugin's Python environment is made once with managed Python and hashed, binary-only requirements", async () => {
  const { dir, root, calls, runtimes, meta } = setup();
  writeFileSync(join(root, "python", "requirements.txt"), `pillow==10.4.0 --hash=sha256:${"a".repeat(64)}\n`);
  const plugin = meta("python/requirements.txt");
  assert.equal(runtimes.status(plugin, "@ann/convert").state, "missing");
  const [python, again] = await Promise.all([runtimes.prepare(plugin, "@ann/convert"), runtimes.prepare(plugin, "@ann/convert")]);
  assert.equal(python, again);
  assert.ok(python.startsWith(join(dir, "runtimes", "venvs", "ann+convert")));
  assert.ok(python.endsWith(join("bin", "python")));
  const venv = calls[1][2];
  assert.deepEqual(calls, [
    ["ensure", "uv", true],
    ["/bin/uv", "venv", venv, "--python", ">=3.11", "--no-project", "only-managed"],
    ["/bin/uv", "pip", "install", "--python", `${venv}/bin/python`, "--require-hashes", "--only-binary", ":all:", "-r", `${root.replace(dir, "<dir>").replaceAll("\\", "/")}/python/requirements.txt`, "only-managed"],
  ]);
  assert.deepEqual(runtimes.status(plugin, "@ann/convert"), { state: "ready" });
  await runtimes.prepare(plugin, "@ann/convert");
  assert.equal(calls.length, 3, "a ready environment is reused");
});

test("changed requirements make a new environment and remove the old one", async () => {
  const { root, runtimes, meta } = setup();
  const file = join(root, "python", "requirements.txt");
  writeFileSync(file, `a==1 --hash=sha256:${"a".repeat(64)}\n`);
  const first = await runtimes.prepare(meta("python/requirements.txt"), "@ann/convert");
  writeFileSync(file, `a==2 --hash=sha256:${"b".repeat(64)}\n`);
  const second = await runtimes.prepare(meta("python/requirements.txt"), "@ann/convert");
  assert.notEqual(first, second);
  assert.equal(existsSync(join(first, "..", "..", READY_MARK)), false);
  assert.equal(existsSync(join(second, "..", "..", READY_MARK)), true);
});

test("a failed setup reports uv's reason and is not marked ready", async () => {
  const { runtimes, meta } = setup({ fail: "venv" });
  await assert.rejects(runtimes.prepare(meta(), "@ann/convert"), (error) => error.code === "binary-unavailable" && /No interpreter found/.test(error.message));
  assert.equal(runtimes.status(meta(), "@ann/convert").state, "failed");
  await assert.rejects(runtimes.prepare(meta("python/missing.txt"), "@ann/convert"), { code: "binary-unavailable" });
});
