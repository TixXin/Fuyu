import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { isSafeRelativePath } from "@fuyu/plugin-manifest";
import { checkOptions, runProgram } from "./run.mjs";

export const UV_VERSION = "0.13.14";
export const UV = Object.freeze({
  source: `https://github.com/astral-sh/uv/releases/download/${UV_VERSION}/`,
  license: "MIT OR Apache-2.0",
  targets: Object.freeze({
    "win32-x64": { file: "uv-x86_64-pc-windows-msvc.zip", sha256: "6590eab7ee7abf178b34ac8213e3b9ecff61c79c04a4f84cc381481cd0269113", path: "uv.exe" },
    "win32-arm64": { file: "uv-aarch64-pc-windows-msvc.zip", sha256: "9324c585d3f3def97fb20f5964bb30c10356243dc814c334e2b053e40ce3078f", path: "uv.exe" },
    "darwin-arm64": { file: "uv-aarch64-apple-darwin.tar.gz", sha256: "698daab0890891db80485b6f400c1952b322c651f0a2a0213ce933da91e6a368", path: "uv-aarch64-apple-darwin/uv" },
    "darwin-x64": { file: "uv-x86_64-apple-darwin.tar.gz", sha256: "6d070845aa31c6733cc1e6e1900ffbbbfbaad6069a5a52a6ce5f745f179c9c3b", path: "uv-x86_64-apple-darwin/uv" },
    "linux-x64": { file: "uv-x86_64-unknown-linux-gnu.tar.gz", sha256: "7102a7a85acbd33cd847451ead0b1e955ce28029e17ddb6bcc2bbc35f8fa2595", path: "uv-x86_64-unknown-linux-gnu/uv" },
    "linux-arm64": { file: "uv-aarch64-unknown-linux-gnu.tar.gz", sha256: "491d65a789c851fd4c05d7bcd053086bcfd0c949f4bacf80dff267da2d2b16bc", path: "uv-aarch64-unknown-linux-gnu/uv" },
  }),
});
export const RUNTIMES_DIR = "runtimes";
export const READY_MARK = ".fuyu-ready";
export const SETUP_TIMEOUT_MS = 10 * 60_000;
const NO_REQUIREMENTS = "none";

function runtimeError(code, message) {
  return Object.assign(new Error(message), { code });
}

const folderOf = (plugin) => String(plugin).replace(/^@/, "").replace(/[^A-Za-z0-9._-]+/g, "+");

export class PythonRuntimes {
  constructor({ dir, store, platform = process.platform, run = runProgram } = {}) {
    this.root = join(dir, RUNTIMES_DIR);
    this.store = store;
    this.platform = platform;
    this.run = run;
    this.pending = new Map();
    this.failures = new Map();
  }

  layout(meta, plugin) {
    const spec = meta?.declared?.runtimes?.python;
    if (!spec) throw runtimeError("binary-undeclared", "python is not declared in fuyu.runtimes");
    let digest = NO_REQUIREMENTS;
    let requirements = null;
    if (spec.requirements !== undefined) {
      if (!isSafeRelativePath(spec.requirements) || !meta.root) throw runtimeError("binary-unavailable", "fuyu.runtimes.python.requirements is not a file in the plugin");
      requirements = join(meta.root, ...spec.requirements.split("/"));
      try {
        digest = createHash("sha256").update(readFileSync(requirements)).digest("hex").slice(0, 16);
      } catch {
        throw runtimeError("binary-unavailable", `${spec.requirements} is missing from the plugin`);
      }
    }
    const base = join(this.root, "venvs", folderOf(plugin));
    const venv = join(base, digest);
    const python = this.platform === "win32" ? join(venv, "Scripts", "python.exe") : join(venv, "bin", "python");
    return { spec, requirements, base, venv, python, digest };
  }

  status(meta, plugin) {
    let venv;
    try {
      ({ venv } = this.layout(meta, plugin));
    } catch (error) {
      return { state: "failed", reason: error.message };
    }
    if (existsSync(join(venv, READY_MARK))) return { state: "ready" };
    if (this.pending.has(venv)) return { state: "downloading" };
    const failure = this.failures.get(venv);
    return failure ? { state: "failed", reason: failure } : { state: "missing" };
  }

  prepare(meta, plugin) {
    let layout;
    try {
      layout = this.layout(meta, plugin);
    } catch (error) {
      return Promise.reject(error);
    }
    if (existsSync(join(layout.venv, READY_MARK))) return Promise.resolve(layout.python);
    const running = this.pending.get(layout.venv);
    if (running) return running;
    const job = this.build(layout)
      .then(() => {
        this.failures.delete(layout.venv);
        return layout.python;
      })
      .catch((error) => {
        const reason = error?.message ?? String(error);
        this.failures.set(layout.venv, reason);
        throw runtimeError("binary-unavailable", `Python could not be prepared: ${reason}`);
      })
      .finally(() => this.pending.delete(layout.venv));
    this.pending.set(layout.venv, job);
    return job;
  }

  async uv(uv, args) {
    const env = {
      UV_PYTHON_INSTALL_DIR: join(this.root, "python"),
      UV_CACHE_DIR: join(this.root, "cache"),
      UV_PYTHON_PREFERENCE: "only-managed",
      UV_NO_CONFIG: "1",
      UV_NO_PROGRESS: "1",
    };
    const result = await this.run(uv, args, checkOptions({ env, timeoutMs: SETUP_TIMEOUT_MS }), { platform: this.platform });
    if (result.code !== 0) throw runtimeError("uv", `uv ${args[0]} ${args[1] ?? ""} failed: ${(result.stderr || result.stdout).trim().split("\n").slice(-3).join(" ")}`);
  }

  async build({ spec, requirements, base, venv, python }) {
    const uv = await this.store.ensure("uv", UV);
    rmSync(venv, { recursive: true, force: true });
    mkdirSync(base, { recursive: true });
    await this.uv(uv, ["venv", venv, "--python", spec.version.trim(), "--no-project"]);
    if (requirements) await this.uv(uv, ["pip", "install", "--python", python, "--require-hashes", "--only-binary", ":all:", "-r", requirements]);
    writeFileSync(join(venv, READY_MARK), `${new Date().toISOString()}\n`);
    for (const entry of readdirSync(base, { withFileTypes: true })) {
      if (entry.isDirectory() && join(base, entry.name) !== venv) rmSync(join(base, entry.name), { recursive: true, force: true });
    }
  }
}
