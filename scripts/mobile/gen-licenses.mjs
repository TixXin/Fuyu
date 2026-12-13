#!/usr/bin/env node
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const MOBILE_PKG = join(ROOT, "src/mobile/package.json");
const OUTPUT = join(ROOT, "src/mobile/src/ui/settings/licenses.generated.ts");

function cleanUrl(raw) {
  if (typeof raw !== "string") return "";
  const trimmed = raw.trim().replace(/^git\+/, "").replace(/\.git$/, "");
  if (trimmed.startsWith("https://") || trimmed.startsWith("http://")) return trimmed;
  return "";
}

function readPackageMeta(name, fallbackVersion) {
  const candidates = [
    join(ROOT, "src/mobile/node_modules", name, "package.json"),
    join(ROOT, "node_modules", name, "package.json"),
  ];
  for (const file of candidates) {
    if (!existsSync(file)) continue;
    const data = JSON.parse(readFileSync(file, "utf8"));
    const license = typeof data.license === "string" ? data.license : typeof data.license?.type === "string" ? data.license.type : "MIT";
    const repo = typeof data.repository === "string" ? data.repository : data.repository?.url ?? "";
    const url = cleanUrl(data.homepage) || cleanUrl(repo);
    return { name, version: String(data.version ?? fallbackVersion), license, url };
  }
  return { name, version: String(fallbackVersion).replace(/^[~^]/, ""), license: "MIT", url: "" };
}

export function collectMobileLicenses() {
  const pkg = JSON.parse(readFileSync(MOBILE_PKG, "utf8"));
  const deps = pkg.dependencies ?? {};
  return Object.keys(deps)
    .sort((a, b) => a.localeCompare(b))
    .map((name) => readPackageMeta(name, deps[name]));
}

export function formatLicensesModule(entries) {
  const rows = entries.map(
    (entry) => `  { name: ${JSON.stringify(entry.name)}, version: ${JSON.stringify(entry.version)}, license: ${JSON.stringify(entry.license)}, url: ${JSON.stringify(entry.url)} },`,
  );
  return [
    `export type LicenseEntry = { name: string; version: string; license: string; url: string };`,
    ``,
    `export const MOBILE_LICENSES: readonly LicenseEntry[] = [`,
    ...rows,
    `];`,
    ``,
  ].join("\n");
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const content = formatLicensesModule(collectMobileLicenses());
  writeFileSync(OUTPUT, content, "utf8");
  console.log(`wrote ${OUTPUT}`);
}
