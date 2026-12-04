import { spawn } from "node:child_process";
import { existsSync, readdirSync, rmSync, statSync } from "node:fs";
import { join, relative, resolve, sep } from "node:path";
import * as esbuild from "esbuild";
import { build, realPath } from "../build.mjs";

export const TESTS_DIR = "tests";
export const TEST_OUT_DIR = join("build", "test");
export const PLUGIN_ENV = "FUYU_TEST_PLUGIN";
const TEST_FILE = /\.test\.(?:[cm]?[jt]s|[jt]sx)$/;
const SKIP = new Set(["node_modules", "build", "dist"]);

export function findTests(root, dir = join(root, TESTS_DIR)) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir, { withFileTypes: true })
    .sort((a, b) => a.name.localeCompare(b.name))
    .flatMap((entry) => {
      const path = join(dir, entry.name);
      if (entry.isDirectory()) return SKIP.has(entry.name) ? [] : findTests(root, path);
      return entry.isFile() && TEST_FILE.test(entry.name) ? [path] : [];
    });
}

function outputOf(root, outDir, file) {
  const rel = relative(root, file);
  return join(outDir, rel.replace(/\.[^.]+$/, ".mjs"));
}

export async function compileTests(root, files, outDir) {
  await esbuild.build({
    absWorkingDir: root,
    entryPoints: files,
    outdir: outDir,
    outbase: root,
    outExtension: { ".js": ".mjs" },
    bundle: true,
    packages: "external",
    platform: "node",
    format: "esm",
    target: "node22",
    jsx: "automatic",
    sourcemap: "inline",
    logLevel: "silent",
  });
  return files.map((file) => outputOf(root, outDir, file));
}

function pickFiles(root, given, cwd) {
  if (given.length === 0) return findTests(root);
  return given.map((path) => {
    const given = resolve(cwd, path);
    if (!existsSync(given) || !statSync(given).isFile()) throw new Error(`${path} is not a file`);
    const file = realPath(given);
    if (relative(root, file).startsWith("..")) throw new Error(`${path} is not inside the plugin folder ${root}`);
    return file;
  });
}

export async function runTests(dir, { files = [], cwd = process.cwd(), env = process.env, buildOptions = {}, nodeArgs = [], stdout = process.stdout, stderr = process.stderr, onBuilt } = {}) {
  const root = realPath(resolve(dir));
  const tests = pickFiles(root, files, cwd);
  if (tests.length === 0) throw new Error(`no tests: put files named *.test.ts (or .tsx, .mts, .js, .mjs) in ${TESTS_DIR}${sep}`);
  const out = join(root, TEST_OUT_DIR);
  rmSync(out, { recursive: true, force: true });
  const built = await build(root, { ...buildOptions, outDir: join(out, "package") });
  onBuilt?.(built);
  const compiled = await compileTests(root, tests, out);
  const args = ["--test", "--enable-source-maps", ...nodeArgs, ...compiled];
  const { NODE_TEST_CONTEXT: _nested, ...rest } = env;
  const child = spawn(process.execPath, args, { cwd: root, env: { ...rest, [PLUGIN_ENV]: built.outDir }, stdio: ["ignore", "pipe", "pipe"] });
  child.stdout.on("data", (chunk) => stdout.write(chunk));
  child.stderr.on("data", (chunk) => stderr.write(chunk));
  const code = await new Promise((done, fail) => {
    child.on("error", fail);
    child.on("close", (status, signal) => done(status ?? (signal ? 1 : 0)));
  });
  return { code, files: tests, compiled, built };
}
