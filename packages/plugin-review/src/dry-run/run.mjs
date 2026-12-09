import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const DRY_RUN_FORMAT = "fuyu-plugin-dry-run/1";
export const DRY_RUN_SECONDS = 3;
const CHILD = fileURLToPath(new URL("./child.mjs", import.meta.url));

export function toolsRoot() {
  let dir = dirname(realpathSync(fileURLToPath(import.meta.resolve("@fuyu/plugin-base/host"))));
  for (let parent = dirname(dir); ; dir = parent, parent = dirname(dir)) {
    if (existsSync(join(dir, "pnpm-workspace.yaml"))) return dir;
    if (parent === dir) throw new Error("the dry run needs the Fuyu workspace (pnpm-workspace.yaml) around @fuyu/plugin-base");
  }
}

function wait(child, timeoutMs) {
  return new Promise((done) => {
    let stderr = "";
    child.stderr.on("data", (chunk) => {
      stderr = (stderr + chunk).slice(-4000);
    });
    const timer = setTimeout(() => child.kill("SIGKILL"), timeoutMs);
    child.on("exit", (code, signal) => {
      clearTimeout(timer);
      done({ code, signal, stderr });
    });
  });
}

export async function dryRun(pluginDir, { seconds = DRY_RUN_SECONDS, timeoutMs = 60_000, node = process.execPath } = {}) {
  const root = realpathSync(resolve(pluginDir));
  const pkg = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
  const id = pkg.name;
  if (typeof id !== "string" || !id) throw new Error(`${root}/package.json has no name`);
  const owned = [
    ...(Array.isArray(pkg.fuyu?.provides) ? pkg.fuyu.provides : []),
    ...(Array.isArray(pkg.fuyu?.replaces) ? pkg.fuyu.replaces : []),
  ].filter((name) => typeof name === "string");
  const work = realpathSync(mkdtempSync(join(tmpdir(), "fuyu-dry-run-")));
  const out = join(work, "result.json");
  try {
    writeFileSync(join(work, "package.json"), '{ "private": true, "type": "module" }\n');
    writeFileSync(join(work, "plugins.yml"), `- id: ${JSON.stringify(id)}\n  source: dev\n  path: ${JSON.stringify(root)}\n`);
    const args = ["--permission", `--allow-fs-read=${root}`, `--allow-fs-read=${work}`, `--allow-fs-read=${toolsRoot()}`, `--allow-fs-write=${work}`, "--disallow-code-generation-from-strings", CHILD, work, id, String(seconds), out, JSON.stringify(owned)];
    const child = spawn(node, args, { cwd: work, stdio: ["ignore", "ignore", "pipe"], env: { ...process.env, NODE_OPTIONS: "" } });
    const exit = await wait(child, timeoutMs + seconds * 1000);
    if (!existsSync(out)) return { format: DRY_RUN_FORMAT, plugin: id, node: null, state: "failed", error: exit.signal ? `the dry run did not finish within ${Math.round(timeoutMs / 1000)} s` : exit.stderr.trim() || `the dry run exited with ${exit.code}`, applyMs: null, access: null };
    return JSON.parse(readFileSync(out, "utf8"));
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}
