import { spawnSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";

const LEGAL = /^(licen[cs]e|notice|copying|copyright)/i;

export function usedPackages(metadata) {
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const seen = new Set();
  const left = [metadata.resolve.root];
  while (left.length) {
    const id = left.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    for (const dep of nodes.get(id).deps) if (dep.dep_kinds.some((kind) => kind.kind === null)) left.push(dep.pkg);
  }
  seen.delete(metadata.resolve.root);
  return metadata.packages.filter((found) => seen.has(found.id)).sort((a, b) => a.name.localeCompare(b.name, "en") || a.version.localeCompare(b.version, "en"));
}

export function licenseText(packages, read) {
  const texts = new Map();
  for (const found of packages) {
    const name = `${found.name} ${found.version} (${found.license ?? "see its own file"})`;
    for (const text of read(found).map((one) => one.replaceAll("\r\n", "\n").trim()).filter(Boolean)) texts.set(text, [...(texts.get(text) ?? []), name]);
  }
  const every = packages.map((found) => `${found.name} ${found.version}: ${found.license ?? "see below"}${found.repository ? `, ${found.repository}` : ""}`);
  return ["fuyu-page is part of Fuyu, AGPL-3.0-only, https://github.com/TixXin/fuyu. It is built with:", "", ...every,
    ...[...texts].flatMap(([text, names]) => ["", "-".repeat(72), ...names, "", text]), ""].join("\n");
}

function legalFiles(found) {
  const folder = dirname(found.manifest_path);
  const files = readdirSync(folder, { withFileTypes: true }).filter((entry) => entry.isFile() && LEGAL.test(entry.name));
  return files.map((entry) => readFileSync(join(folder, entry.name), "utf8"));
}

export function licensesOf(manifest, triple, cwd) {
  const args = ["metadata", "--format-version", "1", "--locked", "--filter-platform", triple, "--manifest-path", manifest];
  const result = spawnSync("cargo", args, { cwd, encoding: "utf8", maxBuffer: 256 << 20 });
  if (result.status !== 0) throw new Error(`cargo metadata failed: ${result.stderr}`);
  return licenseText(usedPackages(JSON.parse(result.stdout)), legalFiles);
}
