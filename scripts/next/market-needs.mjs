import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const FUYU = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..", "src", "fuyu");
const CONTRACT = /"([a-z0-9][a-z0-9.-]*\/v\d+)"/g;

const host = new Set(Object.values(JSON.parse(readFileSync(join(FUYU, "app", "packaging", "offers.json"), "utf8"))).flat());

function declared(folder) {
  return readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.endsWith(".rs"))
    .flatMap((entry) => [...readFileSync(join(entry.parentPath, entry.name), "utf8").matchAll(CONTRACT)].map((found) => found[1]));
}

const written = new Set(["contracts", "system"].flatMap((part) => declared(join(FUYU, "sdk", part))));

const kindsOf = (manifest) => (manifest.points ?? []).map((point) => point.kind);

export function needsOf(manifest) {
  const uses = (manifest.uses ?? []).filter((name) => host.has(name));
  return [...new Set([...uses, ...kindsOf(manifest)])].sort();
}

const hasWindowWith = (manifest, key) =>
  (manifest.points ?? []).some((point) => point.kind === "plugin-window/v1" && typeof point[key] === "string");

export const webWindowIn = (manifest) => hasWindowWith(manifest, "page");

export const nativePageIn = (manifest) => hasWindowWith(manifest, "native_page");

export function strangersIn(manifest) {
  const names = new Set([...(manifest.uses ?? []), ...kindsOf(manifest)]);
  return [...names].filter((name) => !host.has(name) && !written.has(name)).sort();
}
