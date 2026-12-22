import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, isAbsolute, join, relative, resolve } from "node:path";
import { validateManifest } from "@fuyu/plugin-manifest";
import { bundleClient, bundleHost } from "./bundle.mjs";
import { namedHostImports } from "./compat.mjs";
import { compareDeclarations } from "./declarations.mjs";
import { planEntries } from "./entries.mjs";
import { BuildError } from "./errors.mjs";
import { selectFiles } from "./files.mjs";
import { parseManifestText } from "./manifest-text.mjs";
import { APP_MODULES, DEFAULT_SHARED_MODULES, HOST_EXTERNALS, INSTALLED_PACKAGE_DEPTH } from "./shared.mjs";

export const VERSION = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8")).version;
export const DEFAULT_OUT_DIR = join("build", "package");
export const BUILD_ONLY_FIELDS = [
  "scripts", "dependencies", "devDependencies", "optionalDependencies", "peerDependencies", "peerDependenciesMeta",
  "bundleDependencies", "bundledDependencies", "overrides", "workspaces", "packageManager", "devEngines",
];

function packageDepthOf(depth) {
  if (depth === undefined || depth === null || depth === false) return null;
  if (depth === true) return INSTALLED_PACKAGE_DEPTH;
  if (Number.isInteger(depth) && depth >= 0) return depth;
  throw new BuildError(`packageDepth must be true or a whole number of folders, got ${JSON.stringify(depth)}`);
}

export function resolveBuildOptions(options = {}) {
  const packageDepth = packageDepthOf(options.packageDepth);
  return {
    appKey: options.appKey ?? "fuyu",
    official: options.official ?? false,
    allowExperimental: options.allowExperimental ?? true,
    shared: options.shared ?? DEFAULT_SHARED_MODULES,
    hostExternal: options.hostExternal ?? HOST_EXTERNALS,
    appModules: options.appModules ?? APP_MODULES,
    packageDepth,
    nodeTarget: options.nodeTarget ?? "node22",
    browserTarget: options.browserTarget ?? "es2022",
    sourceMap: options.sourceMap === true,
  };
}

export function realPath(path) {
  if (existsSync(path)) return realpathSync(path);
  const parent = dirname(path);
  return parent === path ? path : join(realPath(parent), basename(path));
}

export function readManifest(dir) {
  const file = join(dir, "package.json");
  if (!existsSync(dir)) throw new BuildError(`there is no folder ${dir}`);
  if (!existsSync(file)) throw new BuildError(`no package.json in ${dir}`, [{ path: "package.json", code: "missing", message: "missing" }]);
  let pkg;
  try {
    pkg = parseManifestText(readFileSync(file, "utf8"));
  } catch (error) {
    throw new BuildError(`package.json is not valid JSON: ${error instanceof Error ? error.message : String(error)}`, [{ path: "package.json", code: "json", message: "invalid JSON" }]);
  }
  if (!pkg || typeof pkg !== "object" || Array.isArray(pkg)) throw new BuildError(`package.json in ${dir} must hold a JSON object`, [{ path: "package.json", code: "type", message: "must be an object" }]);
  return pkg;
}

export function builtManifest(pkg, appKey, nodeApis, builtWith = VERSION) {
  const built = structuredClone(pkg);
  for (const field of BUILD_ONLY_FIELDS) delete built[field];
  built[appKey] = { ...built[appKey], nodeApis, builtWith };
  return built;
}

function verifyOutDir(root, outDir, appKey) {
  const back = relative(outDir, root);
  if (back === "" || (!back.startsWith("..") && !isAbsolute(back))) throw new BuildError(`the output folder ${outDir} must not contain the plugin folder`);
  if (!existsSync(outDir) || readdirSync(outDir).length === 0) return false;
  let previous = null;
  try {
    previous = JSON.parse(readFileSync(join(outDir, "package.json"), "utf8"));
  } catch {
    previous = null;
  }
  if (typeof previous?.[appKey]?.builtWith !== "string") throw new BuildError(`refusing to empty ${outDir}: it is not an earlier build output`);
  return true;
}

function write(outDir, path, data, incremental = false) {
  const file = join(outDir, path);
  const next = Buffer.isBuffer(data) ? data : Buffer.from(data);
  if (incremental && existsSync(file)) {
    try {
      if (Buffer.compare(readFileSync(file), next) === 0) return;
    } catch {}
  }
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, next);
}

function pruneOutDir(outDir, desired, current = outDir) {
  for (const entry of readdirSync(current, { withFileTypes: true })) {
    const full = join(current, entry.name);
    const rel = relative(outDir, full).replace(/\\/g, "/");
    if (entry.isDirectory()) {
      pruneOutDir(outDir, desired, full);
      if (readdirSync(full).length === 0) rmSync(full, { recursive: true, force: true });
    } else if (!desired.has(rel)) {
      rmSync(full, { force: true });
    }
  }
}

export async function build(dir, options = {}) {
  const opts = resolveBuildOptions(options);
  const root = realPath(resolve(dir));
  const outDir = realPath(resolve(root, options.outDir ?? DEFAULT_OUT_DIR));
  const pkg = readManifest(root);
  const source = validateManifest(pkg, { appKey: opts.appKey, official: opts.official, allowExperimental: opts.allowExperimental, stage: "source" });
  if (!source.ok) throw new BuildError("package.json has errors", source.errors);
  const app = pkg[opts.appKey];
  const warnings = source.warnings.filter((issue) => issue.code !== "generated").map((issue) => ({ ...issue }));
  const plan = planEntries(root, app, opts.appKey);
  const outputs = new Map();
  let host = null;
  let nodeApis = [];
  if (plan.host) {
    const result = await bundleHost({ dir: root, outDir, entry: plan.host.source, output: plan.host.output, external: opts.hostExternal, target: opts.nodeTarget, sourceMap: opts.sourceMap });
    outputs.set(plan.host.output, result.code);
    warnings.push(...result.warnings);
    host = { file: plan.host.output, text: result.code };
    nodeApis = result.nodeApis;
  }
  const clients = [];
  const sharedModules = new Set();
  for (const client of plan.clients) {
    const result = await bundleClient({
      dir: root,
      outDir,
      entry: client.source,
      output: client.output,
      plugin: pkg.name,
      shared: opts.shared,
      packageDepth: opts.packageDepth,
      appModules: opts.appModules,
      target: opts.browserTarget,
      sourceMap: opts.sourceMap,
    });
    outputs.set(client.output, result.code);
    if (result.cssFile && result.css) outputs.set(result.cssFile, result.css);
    warnings.push(...result.warnings);
    clients.push({ file: client.output, text: result.code });
    for (const name of result.shared) sharedModules.add(name);
  }
  if (plan.config) outputs.set(plan.config.output, readFileSync(join(root, plan.config.source)));
  const files = selectFiles(root, app, pkg.files, { exclude: [outDir], warn: (issue) => warnings.push(issue) });
  warnings.push(...compareDeclarations({ app, appKey: opts.appKey, host, clients, nodeApis, sourceNodeApis: app.nodeApis }));

  const manifest = builtManifest(pkg, opts.appKey, nodeApis);
  const built = validateManifest(manifest, { appKey: opts.appKey, official: opts.official, allowExperimental: opts.allowExperimental, stage: "built" });
  if (!built.ok) throw new BuildError("the built package.json has errors", built.errors);

  const hadPrevious = verifyOutDir(root, outDir, opts.appKey);
  const incremental = opts.sourceMap && hadPrevious;
  if (hadPrevious && !incremental) rmSync(outDir, { recursive: true, force: true });
  mkdirSync(outDir, { recursive: true });
  const all = ["package.json", ...outputs.keys(), ...files].sort();
  write(outDir, "package.json", `${JSON.stringify(manifest, null, 2)}\n`, incremental);
  for (const [path, data] of outputs) write(outDir, path, data, incremental);
  for (const path of files) {
    if (incremental) {
      write(outDir, path, readFileSync(join(root, path)), true);
    } else {
      mkdirSync(dirname(join(outDir, path)), { recursive: true });
      copyFileSync(join(root, path), join(outDir, path));
    }
  }
  if (incremental) pruneOutDir(outDir, new Set(all));
  const namedImports = namedHostImports({ host, clients, shared: opts.shared, appKey: opts.appKey });
  return { dir: root, outDir, manifest, nodeApis, files: all, sharedModules: [...sharedModules].sort(), namedImports, warnings };
}
