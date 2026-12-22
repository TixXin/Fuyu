import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { isUnsafeKey } from "./object-keys.mjs";

const bare = () => Object.create(null);

export function readOverrides(file) {
  try {
    const parsed = JSON.parse(readFileSync(file, "utf8"));
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return bare();
    const clean = bare();
    for (const [plugin, map] of Object.entries(parsed)) {
      if (isUnsafeKey(plugin) || !map || typeof map !== "object" || Array.isArray(map)) continue;
      const entries = Object.entries(map).filter(([command, val]) => !isUnsafeKey(command) && typeof val === "string");
      if (entries.length > 0) clean[plugin] = Object.assign(bare(), Object.fromEntries(entries));
    }
    return clean;
  } catch {
    return bare();
  }
}

export function applyOverride(overrides, plugin, command, keybinding) {
  if (keybinding === null) {
    if (overrides[plugin]) {
      delete overrides[plugin][command];
      if (Object.keys(overrides[plugin]).length === 0) delete overrides[plugin];
    }
    return;
  }
  overrides[plugin] ??= bare();
  overrides[plugin][command] = keybinding;
}

export function writeOverrides(file, overrides) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, `${JSON.stringify(overrides, null, 2)}\n`);
}
