import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { compareVersions } from "./channel.mjs";

const JSX_NEXT_SINCE = /\bsince=(?:"next"|\{"next"\})/g;
const JSX_ANY_SINCE = /\bsince=(?:"([^"]+)"|\{"([^"]+)"\})/g;
const SEMVER = /^(\d+\.\d+\.\d+)(?:-beta\.\d+)?$/;

const SEARCH_INDEX_FILE = "src/desktop/ui/windows/settings/searchIndex.json";
const WHATS_NEW_INDEX_FILE = "src/desktop/ui/windows/settings/whatsNewIndex.json";

export function stampSinceText(text, version) {
  let count = 0;
  const next = text.replace(JSX_NEXT_SINCE, () => {
    count += 1;
    return `since="${version}"`;
  });
  return { text: next, count };
}

export function pruneSinceText(text, expiredSet) {
  if (!expiredSet || expiredSet.size === 0) return { text, count: 0 };
  let count = 0;
  const next = text.replace(/\s*\bsince=(?:"([^"]+)"|\{"([^"]+)"\})/g, (match, doubleQuoted, braced) => {
    const version = doubleQuoted ?? braced;
    if (!expiredSet.has(version)) return match;
    count += 1;
    return "";
  });
  return { text: next, count };
}

export function expiredSinceVersions(versions, currentVersion, keepBases = 3) {
  const valid = [...new Set(versions)].filter((version) => SEMVER.test(version) && compareVersions(version, currentVersion) <= 0);
  valid.sort((a, b) => compareVersions(b, a));
  const keptBases = new Set();
  for (const version of valid) {
    const base = version.match(SEMVER)[1];
    if (keptBases.size < keepBases) keptBases.add(base);
  }
  return valid.filter((version) => !keptBases.has(version.match(SEMVER)[1])).reverse();
}

function walkTsFiles(dir, found = []) {
  if (!existsSync(dir)) return found;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walkTsFiles(full, found);
    else if (/\.(tsx?|mts)$/.test(entry.name)) found.push(full);
  }
  return found;
}

function readIndex(fullPath) {
  if (!existsSync(fullPath)) return null;
  try {
    const parsed = JSON.parse(readFileSync(fullPath, "utf8"));
    return parsed && Array.isArray(parsed.entries) ? parsed : null;
  } catch {
    return null;
  }
}

function collectSourceInfo(rootDir) {
  const tsFiles = walkTsFiles(path.join(rootDir, "src", "desktop", "ui"));
  const entries = [];
  const versions = [];
  for (const file of tsFiles) {
    const original = readFileSync(file, "utf8");
    const rel = path.relative(rootDir, file).replaceAll("\\", "/");
    let hasNext = false;
    const foundVersions = [];
    for (const match of original.matchAll(JSX_ANY_SINCE)) {
      const value = match[1] ?? match[2];
      if (value === "next") hasNext = true;
      else if (SEMVER.test(value)) {
        versions.push(value);
        foundVersions.push(value);
      }
    }
    entries.push({ file, rel, original, hasNext, foundVersions });
  }
  return { entries, versions };
}

export function findSourceNextSince(rootDir) {
  return collectSourceInfo(rootDir).entries.filter((entry) => entry.hasNext).map((entry) => entry.rel);
}

export function sourceNextSinceProblem(rootDir, version) {
  const files = findSourceNextSince(rootDir);
  if (files.length === 0) return null;
  return `Source files still contain explicit since="next" (${files.join(", ")}). Run \`pnpm settings:prune-since ${version}\` first, commit them as \`chore(settings): stamp since="${version}"\`, then run \`pnpm release:version ${version}\` again.`;
}

export function stampNextSince(rootDir, version, keepBases = 3) {
  const stampedFiles = new Set();
  let prunedCount = 0;
  const { entries: sourceEntries, versions: sourceVersions } = collectSourceInfo(rootDir);
  const allVersions = [...sourceVersions];

  const searchPath = path.join(rootDir, SEARCH_INDEX_FILE);
  const whatsNewPath = path.join(rootDir, WHATS_NEW_INDEX_FILE);
  const searchDoc = readIndex(searchPath);
  const whatsNewDoc = readIndex(whatsNewPath);

  let indexStamped = 0;
  if (searchDoc) {
    for (const entry of searchDoc.entries) {
      if (entry.since === "next") {
        entry.since = version;
        indexStamped += 1;
      }
      if (typeof entry.since === "string" && SEMVER.test(entry.since)) allVersions.push(entry.since);
    }
  }
  if (whatsNewDoc) {
    for (const entry of whatsNewDoc.entries) {
      if (entry.since === "next") {
        entry.since = version;
        if (!searchDoc) indexStamped += 1;
      }
      if (typeof entry.since === "string" && SEMVER.test(entry.since)) allVersions.push(entry.since);
    }
  }
  const expired = expiredSinceVersions(allVersions, version, keepBases);
  const expiredSet = new Set(expired);
  const sourceFiles = sourceEntries
    .filter((entry) => entry.hasNext || entry.foundVersions.some((value) => expiredSet.has(value)))
    .map((entry) => entry.rel);

  if (searchDoc) {
    const before = readFileSync(searchPath, "utf8");
    const nextEntries = searchDoc.entries.map((entry) => {
      if (typeof entry.since === "string" && expiredSet.has(entry.since)) {
        prunedCount += 1;
        const { since: _, ...rest } = entry;
        return rest;
      }
      return entry;
    });
    const after = `${JSON.stringify({ ...searchDoc, entries: nextEntries }, null, 2)}\n`;
    if (after !== before) {
      writeFileSync(searchPath, after);
      stampedFiles.add(SEARCH_INDEX_FILE);
    }
  }

  if (whatsNewDoc) {
    const before = readFileSync(whatsNewPath, "utf8");
    const nextEntries = whatsNewDoc.entries.filter((entry) => !(typeof entry.since === "string" && expiredSet.has(entry.since)));
    if (!searchDoc) prunedCount += whatsNewDoc.entries.length - nextEntries.length;
    const after = `${JSON.stringify({ ...whatsNewDoc, entries: nextEntries }, null, 2)}\n`;
    if (after !== before) {
      writeFileSync(whatsNewPath, after);
      stampedFiles.add(WHATS_NEW_INDEX_FILE);
    }
  }

  return {
    files: [...stampedFiles],
    count: indexStamped,
    prunedCount,
    expired,
    sourceFiles,
  };
}

export function pruneSourceSince(rootDir, version, keepBases = 3) {
  const { entries: sourceEntries, versions: sourceVersions } = collectSourceInfo(rootDir);
  const allVersions = [...sourceVersions];
  const searchDoc = readIndex(path.join(rootDir, SEARCH_INDEX_FILE));
  const whatsNewDoc = readIndex(path.join(rootDir, WHATS_NEW_INDEX_FILE));
  for (const doc of [searchDoc, whatsNewDoc]) {
    if (!doc) continue;
    for (const entry of doc.entries) {
      if (typeof entry.since === "string" && SEMVER.test(entry.since)) allVersions.push(entry.since);
    }
  }
  if (SEMVER.test(version)) allVersions.push(version);
  const expired = expiredSinceVersions(allVersions, version, keepBases);
  const expiredSet = new Set(expired);
  const files = [];
  let stampedCount = 0;
  let prunedCount = 0;

  for (const { file, rel, original } of sourceEntries) {
    const stamped = stampSinceText(original, version);
    const pruned = pruneSinceText(stamped.text, expiredSet);
    if (pruned.text !== original) {
      writeFileSync(file, pruned.text);
      files.push(rel);
      stampedCount += stamped.count;
      prunedCount += pruned.count;
    }
  }

  return { files, stampedCount, prunedCount, expired };
}

export function parsePruneSinceVersion(argv) {
  const raw = argv[0];
  if (!raw) return { error: "Missing version. Usage: pnpm settings:prune-since <version>" };
  const version = raw.replace(/^v/, "");
  if (!SEMVER.test(version)) return { error: `Invalid version "${raw}". Usage: pnpm settings:prune-since <version>` };
  return { version };
}

function runCli(argv) {
  if (argv.includes("--help") || argv.includes("-h")) {
    console.log("Usage: pnpm settings:prune-since <version>");
    console.log('  Stamps since="next" and removes expired since props from src/desktop/ui source files.');
    return;
  }
  const parsed = parsePruneSinceVersion(argv);
  if (parsed.error) {
    console.error(`✗ ${parsed.error}`);
    process.exit(1);
  }
  const { version } = parsed;
  const result = pruneSourceSince(process.cwd(), version);
  if (result.files.length === 0) {
    console.log(`No source files needed since updates for ${version}.`);
    return;
  }
  if (result.stampedCount > 0) console.log(`✓ stamped ${result.stampedCount} source since="next" prop(s) → ${version}`);
  if (result.prunedCount > 0) console.log(`✓ pruned ${result.prunedCount} expired source since prop(s): ${result.expired.join(", ")}`);
  console.log(`  updated: ${result.files.join(", ")}`);
}

if (process.argv[1] && pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url) {
  runCli(process.argv.slice(2));
}
