#!/usr/bin/env node
import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const MOBILE_DIR = join(ROOT, "src/mobile");
const OUTPUT = join(MOBILE_DIR, "src/ui/settings/licenses.generated.ts");
const LICENSE_FILE = /^(licen[sc]e|copying|unlicen[sc]e)(\.|-|$)/i;
const NOTICE_LINE = /^\s*(copyright\b|\(c\)\s|©)/i;
const SHORT_TEXT = 3000;
const MAX_NOTICE = 400;
const GITHUB = "https://github.com/";

function cleanUrl(raw) {
  if (typeof raw !== "string") return "";
  const trimmed = raw.trim().replace(/^git\+/, "").replace(/\.git$/, "").replace(/^git:\/\//, "https://");
  if (trimmed.startsWith("https://") || trimmed.startsWith("http://")) return trimmed;
  const hosted = /^github:(.+)$/.exec(trimmed);
  return hosted ? `https://github.com/${hosted[1]}` : "";
}

function licenseName(data) {
  if (typeof data.license === "string") return data.license;
  if (typeof data.license?.type === "string") return data.license.type;
  if (Array.isArray(data.licenses) && typeof data.licenses[0]?.type === "string") return data.licenses[0].type;
  return "";
}

function findPackageDir(name, from) {
  for (let dir = from; ; dir = dirname(dir)) {
    const file = join(dir, "node_modules", name, "package.json");
    if (existsSync(file)) return dirname(realpathSync(file));
    if (dirname(dir) === dir) return null;
  }
}

function readLicenseText(dir) {
  const file = readdirSync(dir).filter((item) => LICENSE_FILE.test(item)).sort()[0];
  if (!file) return "";
  try {
    return readFileSync(join(dir, file), "utf8").replace(/\r\n?/g, "\n").replace(/^﻿/, "").trim();
  } catch {
    return "";
  }
}

export function splitLicenseText(text) {
  if (!text) return { notice: "", body: "" };
  if (text.length >= SHORT_TEXT) return { notice: "", body: text };
  const lines = text.split("\n");
  const notice = lines.filter((line) => NOTICE_LINE.test(line)).map((line) => line.trim());
  const body = lines.filter((line) => !NOTICE_LINE.test(line)).join("\n").replace(/\n{3,}/g, "\n\n").trim();
  return { notice: notice.join("\n").slice(0, MAX_NOTICE), body };
}

function describe(dir, fallbackName) {
  const data = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  const repo = typeof data.repository === "string" ? data.repository : data.repository?.url ?? "";
  const { notice, body } = splitLicenseText(readLicenseText(dir));
  return {
    name: String(data.name ?? fallbackName),
    version: String(data.version ?? ""),
    license: licenseName(data) || "UNKNOWN",
    url: cleanUrl(data.homepage) || cleanUrl(repo),
    notice,
    body,
    deps: Object.keys({ ...data.dependencies, ...data.optionalDependencies }),
  };
}

export function collectMobileLicenses() {
  const pkg = JSON.parse(readFileSync(join(MOBILE_DIR, "package.json"), "utf8"));
  const deps = pkg.dependencies ?? {};
  return Object.keys(deps)
    .sort((a, b) => a.localeCompare(b))
    .map((name) => {
      const dir = findPackageDir(name, MOBILE_DIR);
      if (!dir) return { name, version: String(deps[name]).replace(/^[~^]/, ""), license: "MIT", url: "", notice: "", body: "" };
      return describe(dir, name);
    });
}

export function collectIndirectLicenses() {
  const direct = new Set(Object.keys(JSON.parse(readFileSync(join(MOBILE_DIR, "package.json"), "utf8")).dependencies ?? {}));
  const seen = new Map();
  const walk = (dir, fallbackName) => {
    const info = describe(dir, fallbackName);
    const key = `${info.name}@${info.version}`;
    if (seen.has(key)) return;
    seen.set(key, info);
    for (const name of info.deps) {
      const next = findPackageDir(name, dir);
      if (next) walk(next, name);
    }
  };
  for (const name of direct) {
    const dir = findPackageDir(name, MOBILE_DIR);
    if (dir) walk(dir, name);
  }
  return [...seen.values()]
    .filter((info) => !direct.has(info.name))
    .sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
}

export function formatLicensesModule(direct, indirect = []) {
  const texts = [];
  const index = new Map();
  const textId = (entry) => {
    if (!entry.body) return -1;
    const long = entry.body.length >= SHORT_TEXT;
    const key = createHash("sha1").update(long ? `kind:${entry.license}` : entry.body.replace(/\s+/g, " ")).digest("hex");
    if (!index.has(key)) {
      index.set(key, texts.length);
      texts.push(entry.body);
    }
    return index.get(key);
  };
  const row = (entry) => `  [${[entry.name, entry.version, entry.license, entry.url.replace(GITHUB, "gh:"), entry.notice ?? ""].map((value) => JSON.stringify(value)).join(", ")}, ${textId(entry)}],`;
  const directRows = direct.map(row);
  const indirectRows = indirect.map(row);
  return [
    `export type LicenseEntry = { name: string; version: string; license: string; url: string; notice: string; text: number };`,
    `const GITHUB = "https://github.com/";`,
    `type Row = readonly [string, string, string, string, string, number];`,
    ``,
    'const entry = ([name, version, license, url, notice, text]: Row): LicenseEntry => ({ name, version, license, url: url.startsWith("gh:") ? GITHUB + url.slice(3) : url, notice, text });',
    ``,
    `export const LICENSE_TEXTS: readonly string[] = [`,
    ...texts.map((text) => `  ${JSON.stringify(text)},`),
    `];`,
    ``,
    `export const MOBILE_LICENSES: readonly LicenseEntry[] = ([`,
    ...directRows,
    `] as Row[]).map(entry);`,
    ``,
    `export const INDIRECT_LICENSES: readonly LicenseEntry[] = ([`,
    ...indirectRows,
    `] as Row[]).map(entry);`,
    ``,
  ].join("\n");
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const content = formatLicensesModule(collectMobileLicenses(), collectIndirectLicenses());
  writeFileSync(OUTPUT, content, "utf8");
  console.log(`wrote ${OUTPUT} (${Buffer.byteLength(content)} bytes)`);
}
