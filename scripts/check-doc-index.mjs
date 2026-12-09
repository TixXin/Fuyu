import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const ROOT = process.cwd();

function extractRefs(markdown) {
  const refs = new Set();
  for (const match of markdown.matchAll(/!?\[[^\]]*\]\(([^)]+)\)/g)) {
    const raw = match[1].trim().split("#")[0].split("?")[0];
    if (raw) refs.add(raw.replace(/^\.?\//, ""));
  }
  for (const match of markdown.matchAll(/`([^`\n]+)`/g)) {
    const raw = match[1].trim();
    if (raw) refs.add(raw.replace(/^\.?\//, ""));
  }
  return refs;
}

function hasPathRef(refs, target) {
  const clean = target.replace(/\/$/, "");
  for (const ref of refs) {
    const norm = ref.replace(/\/$/, "");
    if (norm === clean || norm === `docs/${clean}` || norm.startsWith(`${clean}/`)) {
      return true;
    }
  }
  return false;
}

function directFolders(trackedFiles, prefix) {
  const dirs = new Set();
  for (const file of trackedFiles) {
    if (!file.startsWith(prefix)) continue;
    const rest = file.slice(prefix.length);
    const slash = rest.indexOf("/");
    if (slash > 0) dirs.add(rest.slice(0, slash));
  }
  return [...dirs].sort();
}

export function findMissingIndexEntries({
  trackedFiles,
  docsReadme,
  researchReadme,
  investigationsReadme,
}) {
  const missing = [];
  const docsRefs = extractRefs(docsReadme);

  for (const dir of directFolders(trackedFiles, "docs/")) {
    if (!hasPathRef(docsRefs, dir)) {
      missing.push({ indexFile: "docs/README.md", missing: `docs/${dir}/` });
    }
  }

  for (const file of trackedFiles) {
    if (!file.startsWith("docs/")) continue;
    const rest = file.slice("docs/".length);
    if (!rest.includes("/") && rest.endsWith(".md") && rest !== "README.md") {
      if (!hasPathRef(docsRefs, rest)) {
        missing.push({ indexFile: "docs/README.md", missing: file });
      }
    }
    if (rest.startsWith("architecture/")) {
      const archRest = rest.slice("architecture/".length);
      if (!archRest.includes("/") && archRest.endsWith(".md")) {
        if (!hasPathRef(docsRefs, rest)) {
          missing.push({ indexFile: "docs/README.md", missing: file });
        }
      }
    }
  }

  const researchRefs = extractRefs(researchReadme);
  for (const dir of directFolders(trackedFiles, "docs/research/")) {
    if (!hasPathRef(researchRefs, dir)) {
      missing.push({ indexFile: "docs/research/README.md", missing: `docs/research/${dir}/` });
    }
  }

  const invRefs = extractRefs(investigationsReadme);
  for (const dir of directFolders(trackedFiles, "docs/investigations/")) {
    if (!hasPathRef(invRefs, dir)) {
      missing.push({
        indexFile: "docs/investigations/README.md",
        missing: `docs/investigations/${dir}/`,
      });
    }
  }

  return missing;
}

function main() {
  const trackedFiles = execFileSync("git", ["ls-files", "docs/"], { cwd: ROOT, encoding: "utf8" })
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  const missing = findMissingIndexEntries({
    trackedFiles,
    docsReadme: fs.readFileSync(path.join(ROOT, "docs/README.md"), "utf8"),
    researchReadme: fs.readFileSync(path.join(ROOT, "docs/research/README.md"), "utf8"),
    investigationsReadme: fs.readFileSync(path.join(ROOT, "docs/investigations/README.md"), "utf8"),
  });
  if (missing.length > 0) {
    for (const item of missing) {
      console.error(`${item.indexFile}: missing index entry for ${item.missing}`);
    }
    console.error(`[check:doc-index] ${missing.length} unindexed doc path(s).`);
    process.exit(1);
  }
  console.log("[check:doc-index] docs/README.md, research/README.md, investigations/README.md all up to date.");
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) main();
