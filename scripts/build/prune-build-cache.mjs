import { existsSync, lstatSync, readdirSync, readFileSync, realpathSync, rmSync, statfsSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { readPackages } from "../check/cargo-manifest.mjs";
import { RUST_WORKSPACES } from "../check/rust-roots.mjs";
import { currentCheckout, mainCheckout, PUBLISH_DIR, targetDir } from "./build-dirs.mjs";

const REPO = fileURLToPath(new URL("../..", import.meta.url));

export const MAX_AGE_DAYS = 3;
export const KEEP = 3;
const DAY_MS = 24 * 60 * 60 * 1000;

const INCREMENTAL_UNIT = /^(.+)-([0-9a-z]+)$/;
const TEMP_ARCHIVE = /^\.tmp.*\.temp-archive$/;
const LANE_DIR = /^lane-(\d+|build)$/;
const KNOWN_DIRS = new Set(["debug", "release", "agents", PUBLISH_DIR, "wasm32-wasip1", "wasm32-wasip2", "package", "tmp"]);

export function staleUnits(units, cutoff, keep = KEEP) {
  const byCrate = new Map();
  for (const unit of units) byCrate.set(unit.crate, [...(byCrate.get(unit.crate) ?? []), unit]);
  const stale = [];
  for (const group of byCrate.values()) {
    group.sort((a, b) => b.mtimeMs - a.mtimeMs);
    for (const unit of group.slice(keep)) if (unit.mtimeMs < cutoff) stale.push(unit.unit);
  }
  return stale.sort();
}

export function groupUnits(names, pattern, mtimeOf) {
  const units = new Map();
  const entriesOf = new Map();
  for (const name of names) {
    const match = pattern.exec(name);
    if (!match) continue;
    const unit = `${match[1]}-${match[2]}`;
    const mtimeMs = mtimeOf(name);
    const known = units.get(unit);
    units.set(unit, { unit, crate: match[1], mtimeMs: Math.max(known?.mtimeMs ?? 0, mtimeMs) });
    entriesOf.set(unit, [...(entriesOf.get(unit) ?? []), name]);
  }
  return { units: [...units.values()], entriesOf };
}

export function sizeOf(file) {
  let stat;
  try {
    stat = lstatSync(file);
  } catch {
    return 0;
  }
  if (!stat.isDirectory()) return stat.size;
  return readdirSync(file).reduce((sum, name) => sum + sizeOf(path.join(file, name)), 0);
}

function mtime(file) {
  try {
    return lstatSync(file).mtimeMs;
  } catch {
    return 0;
  }
}

function list(dir) {
  try {
    return readdirSync(dir);
  } catch {
    return [];
  }
}

const PROFILE_DEPTH = 3;

function isProfile(dir) {
  return ["deps", "incremental", "build"].some((sub) => existsSync(path.join(dir, sub)));
}

export function profileDirs(target, depth = PROFILE_DEPTH) {
  return list(target).flatMap((name) => {
    const dir = path.join(target, name);
    if (isProfile(dir)) return [dir];
    return depth > 1 ? profileDirs(dir, depth - 1) : [];
  });
}

export const RECENT_MS = 60 * 60 * 1000;
export const MAX_UNITS = 8;
export const KEEP_LIBRARIES = 2;
export const LOW_FREE_BYTES = 40 * 1024 ** 3;
const OBJECT_FILE = /\.rcgu\.o$/;
const FINGERPRINT_EXTRA = /^(?:dep-|output-|invoked\.)|\.json$/;

function newest(dir) {
  return Math.max(mtime(dir), ...list(dir).map((name) => mtime(path.join(dir, name))));
}

export function crateBuildUnits(crateDir) {
  return list(crateDir).map((hash) => {
    const dir = path.join(crateDir, hash);
    const fingerprint = path.join(dir, "fingerprint");
    const kind = list(fingerprint).find((name) => !FINGERPRINT_EXTRA.test(name)) ?? "";
    return { unit: dir, crate: kind, mtimeMs: Math.max(mtime(dir), newest(fingerprint)) };
  });
}

function littleEndianHex(number) {
  const bytes = Buffer.alloc(8);
  bytes.writeBigUInt64LE(BigInt(number));
  return bytes.toString("hex");
}

export function readFingerprint(unitDir, kind) {
  const file = path.join(unitDir, "fingerprint", kind);
  try {
    const { features, profile, path: source, deps } = JSON.parse(readFileSync(`${file}.json`, "utf8"), (_key, value, { source: digits }) => (typeof value === "number" ? digits : value));
    return { hash: readFileSync(file, "utf8").trim(), uses: deps.map((dep) => littleEndianHex(dep[3])), variant: [features, profile, source].join("|") };
  } catch {
    return null;
  }
}

function usedHashes(units, kept) {
  const byHash = new Map(units.map((unit) => [unit.hash, unit]));
  const used = new Set();
  const waiting = kept.flatMap((unit) => unit.uses);
  while (waiting.length) {
    const hash = waiting.pop();
    if (used.has(hash) || !byHash.has(hash)) continue;
    used.add(hash);
    waiting.push(...byHash.get(hash).uses);
  }
  return used;
}

export function staleLibraries(buildDir, own, staleOwn, { cutoff, recent }) {
  const units = list(buildDir).flatMap((crate) => crateBuildUnits(path.join(buildDir, crate)).flatMap((unit) => {
    const known = unit.crate && readFingerprint(unit.unit, unit.crate);
    if (!known) return [];
    const script = unit.crate.startsWith("run-") ? known.uses.join() : "";
    return [{ ...unit, ...known, own: own.has(crate), crate: [crate, unit.crate, known.variant, script].join("|") }];
  }));
  const used = usedHashes(units, units.filter((unit) => unit.own && !staleOwn.has(unit.unit)));
  const libraries = units.filter((unit) => !unit.own);
  if (!libraries.some((unit) => used.has(unit.hash))) return [];
  const surplus = new Set(staleUnits(libraries, recent, KEEP_LIBRARIES));
  const unusedSince = Math.min(cutoff, recent);
  return libraries.filter((unit) => !used.has(unit.hash) && (surplus.has(unit.unit) || unit.mtimeMs < unusedSince)).map((unit) => unit.unit).sort();
}

function touched(file) {
  try {
    const stat = lstatSync(file);
    return Math.max(stat.mtimeMs, stat.ctimeMs);
  } catch {
    return Infinity;
  }
}

export function leftoverObjects(unitDir, recent) {
  const lastBuild = mtime(path.join(unitDir, "fingerprint", "invoked.timestamp"));
  if (!lastBuild || lastBuild >= recent) return [];
  const out = path.join(unitDir, "out");
  return list(out).filter((name) => OBJECT_FILE.test(name)).map((name) => path.join(out, name)).filter((file) => touched(file) < lastBuild);
}

export function pruneRules({ now, maxAgeDays, pressure }) {
  const recent = now - RECENT_MS;
  return [
    { keep: KEEP, cutoff: now - maxAgeDays * DAY_MS },
    { keep: MAX_UNITS, cutoff: recent },
    ...(pressure ? [{ keep: KEEP, cutoff: recent }] : []),
  ];
}

function staleByRules(units, rules) {
  return [...new Set(rules.flatMap((rule) => staleUnits(units, rule.cutoff, rule.keep)))].sort();
}

export function freeBytes(dir) {
  try {
    const stat = statfsSync(dir);
    return stat.bavail * stat.bsize;
  } catch {
    return Infinity;
  }
}

export function crateNames(workspace = RUST_WORKSPACES[0], root = REPO) {
  return readPackages(root, workspace).flatMap((found) => [found.name, found.lib].filter(Boolean));
}

function cratePatterns(names) {
  const units = names.map((name) => name.replaceAll("-", "_"));
  const unit = units.length ? new RegExp(`^(?:lib)?(${units.join("|")})-([0-9a-z]+)(?:\\.|$)`) : /(?!)/;
  return { unit, dirs: new Set(names) };
}

function profileItems(profile, rules, own) {
  const cutoff = rules[0].cutoff;
  const items = [];
  const incremental = path.join(profile, "incremental");
  const caches = groupUnits(list(incremental), INCREMENTAL_UNIT, (name) => mtime(path.join(incremental, name)));
  for (const unit of staleByRules(caches.units, rules)) items.push({ path: path.join(incremental, unit), kind: "incremental" });
  for (const sub of ["deps", "build", ".fingerprint"]) {
    const dir = path.join(profile, sub);
    const names = list(dir).filter((name) => !(sub === "build" && own.dirs.has(name)));
    if (sub === "build") {
      const staleOwn = new Set();
      for (const crate of list(dir).filter((name) => own.dirs.has(name))) {
        const units = crateBuildUnits(path.join(dir, crate));
        const stale = new Set(staleByRules(units, rules));
        for (const { unit } of units) {
          if (stale.has(unit)) {
            staleOwn.add(unit);
            items.push({ path: unit, kind: "own" });
          } else {
            for (const file of leftoverObjects(unit, rules[1].cutoff)) items.push({ path: file, kind: "object" });
          }
        }
      }
      for (const unit of staleLibraries(dir, own.dirs, staleOwn, { cutoff, recent: rules[1].cutoff })) items.push({ path: unit, kind: "library" });
    }
    const built = groupUnits(names, own.unit, (name) => mtime(path.join(dir, name)));
    for (const unit of staleByRules(built.units, rules)) {
      for (const name of built.entriesOf.get(unit)) items.push({ path: path.join(dir, name), kind: "own" });
    }
    for (const name of names) {
      if (TEMP_ARCHIVE.test(name) && mtime(path.join(dir, name)) < cutoff) items.push({ path: path.join(dir, name), kind: "temp" });
    }
  }
  return items;
}

export function plan(target, { now = Date.now(), maxAgeDays = MAX_AGE_DAYS, pressure = freeBytes(target) < LOW_FREE_BYTES, crates = crateNames() } = {}) {
  const rules = pruneRules({ now, maxAgeDays, pressure });
  const own = cratePatterns(crates);
  const items = profileDirs(target).flatMap((profile) => profileItems(profile, rules, own));
  const unknown = [];
  for (const name of list(target)) {
    const dir = path.join(target, name);
    if (!lstatSync(dir).isDirectory()) continue;
    if (LANE_DIR.test(name)) {
      items.push({ path: dir, kind: "lane" });
    } else if (!KNOWN_DIRS.has(name)) {
      unknown.push({ name, days: Math.floor((now - mtime(dir)) / DAY_MS) });
    }
  }
  const lanes = items.filter((item) => item.kind === "lane").map((item) => item.path + path.sep);
  return { items: items.filter((item) => item.kind === "lane" || !lanes.some((lane) => item.path.startsWith(lane))), unknown, pressure };
}

const KIND_NAMES = {
  incremental: "incremental caches",
  own: "old builds of this app",
  library: "old builds of libraries",
  object: "object files left by earlier builds",
  temp: "leftover temp archives",
  lane: "leftover lane previews",
};

export function prune(target, options = {}) {
  const { items, unknown, pressure } = plan(target, options);
  const counts = {};
  let bytes = 0;
  let failed = 0;
  for (const item of items) {
    const size = sizeOf(item.path);
    if (!options.dryRun) {
      try {
        rmSync(item.path, { recursive: true, force: true });
      } catch {
        failed += 1;
        continue;
      }
    }
    bytes += size;
    counts[item.kind] = (counts[item.kind] ?? 0) + 1;
  }
  return { bytes, counts, failed, unknown, pressure };
}

export function summary({ bytes, counts, failed, unknown, pressure }, dryRun = false) {
  const parts = Object.entries(counts).map(([kind, count]) => `${count} ${KIND_NAMES[kind]}`);
  const gb = (bytes / 1024 ** 3).toFixed(1);
  let line = parts.length ? `${dryRun ? "would free" : "freed"} ${gb} GB: ${parts.join(", ")}` : "nothing to delete";
  if (pressure) line += "; disk is low, so only the newest builds were kept";
  if (failed) line += `; ${failed} in use, left for next time`;
  if (unknown.length) line += `; not managed here: ${unknown.map((dir) => `${dir.name} (unused ${dir.days} d)`).join(", ")}`;
  return line;
}

export const USAGE = "usage: pnpm prune:target [--dry-run] [--days N] [--help]";

export function parseArgs(argv) {
  const args = argv.filter((arg) => arg !== "--");
  if (args.includes("--help") || args.includes("-h")) return { help: true };
  const options = { dryRun: false, maxAgeDays: MAX_AGE_DAYS };
  for (let index = 0; index < args.length; index += 1) {
    if (args[index] === "--dry-run") {
      options.dryRun = true;
    } else if (args[index] === "--days" && /^\d+(\.\d+)?$/.test(args[index + 1] ?? "")) {
      options.maxAgeDays = Number(args[(index += 1)]);
    } else {
      return { unknown: args[index] };
    }
  }
  return options;
}

export function mainTargets(main = mainCheckout(), here = currentCheckout()) {
  const [desktop, ...next] = RUST_WORKSPACES;
  const elsewhere = realpathSync(here) === realpathSync(main) ? [] : [here];
  return [
    { workspace: desktop, name: desktop.target, target: targetDir(main) },
    ...next.map((workspace) => ({ workspace, name: workspace.target, target: path.join(main, workspace.target) })),
    ...elsewhere.flatMap((root) => next.map((workspace) => ({ workspace, name: path.join(root, workspace.target), target: path.join(root, workspace.target) }))),
  ];
}

const SCAN_MARK = ".fuyu-pruned";

export function scannedLately(target, { now = Date.now(), free = freeBytes(target) } = {}) {
  const age = now - mtime(path.join(target, SCAN_MARK));
  return free >= LOW_FREE_BYTES && age >= 0 && age < RECENT_MS;
}

function markScanned(target) {
  try {
    writeFileSync(path.join(target, SCAN_MARK), "");
  } catch {
    return;
  }
}

export function pruneMainTarget({ onlyWhenDue = false, targets = mainTargets, ...options } = {}) {
  try {
    for (const { workspace, name, target } of targets()) {
      const desktop = workspace === RUST_WORKSPACES[0];
      if (!desktop && !existsSync(target)) continue;
      if (onlyWhenDue && scannedLately(target)) continue;
      const result = prune(target, { ...options, crates: crateNames(workspace) });
      if (!options.dryRun) markScanned(target);
      if (options.quiet && !result.bytes && !result.failed) continue;
      console.log(`[prune] ${desktop ? "" : `${name}: `}${summary(result, options.dryRun)}`);
    }
  } catch (error) {
    console.warn(`[prune] skipped: ${error.message}`);
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const options = parseArgs(process.argv.slice(2));
  if (options.help) {
    console.log(USAGE);
  } else if (options.unknown) {
    console.error(USAGE);
    process.exitCode = 1;
  } else {
    pruneMainTarget(options);
  }
}
