import { mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { JELLYFISH_STYLES } from "@fuyu/plugin-services";

export const APPEARANCE_FILE = "appearance.json";
export const ISLAND_WINDOW = "island";
export const DEFAULT_APPEARANCE = Object.freeze({ jellyfishStyle: "vector", at: 0 });

function appearanceError(code, message) {
  return Object.assign(new Error(message), { code });
}

export function appearanceFile(dataDir) {
  return join(dataDir, APPEARANCE_FILE);
}

export function normalizeAppearance(value) {
  const style = value?.jellyfishStyle;
  if (!JELLYFISH_STYLES.includes(style)) return DEFAULT_APPEARANCE;
  const at = value?.at;
  return { jellyfishStyle: style, at: typeof at === "number" && Number.isFinite(at) && at > 0 ? at : 0 };
}

export function readAppearance(file) {
  try {
    return normalizeAppearance(JSON.parse(readFileSync(file, "utf8")));
  } catch {
    return DEFAULT_APPEARANCE;
  }
}

export function writeAppearance(file, appearance) {
  const temp = `${file}.tmp`;
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(temp, `${JSON.stringify(appearance)}\n`);
  renameSync(temp, file);
}

export function reportedAppearance(current, params, caller, now) {
  if (caller?.window !== ISLAND_WINDOW || caller.plugin !== undefined) throw appearanceError("forbidden", "appearance/v1 report only answers Fuyu's island window");
  const style = params?.jellyfishStyle;
  if (!JELLYFISH_STYLES.includes(style)) throw appearanceError("bad-params", `appearance/v1 report needs jellyfishStyle, one of ${JELLYFISH_STYLES.join(", ")}`);
  return style === current.jellyfishStyle && current.at > 0 ? current : { jellyfishStyle: style, at: now };
}
