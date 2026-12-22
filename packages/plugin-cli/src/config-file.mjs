import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { UsageError } from "./errors.mjs";
import { parseManifestText } from "./manifest-text.mjs";

const CONFIG_KEYS = ["shared", "hostExternal", "appModules", "packageDepth", "nodeTarget", "browserTarget"];

export function readConfig(file, cwd) {
  if (!file) return {};
  let config;
  try {
    config = parseManifestText(readFileSync(resolve(cwd, file), "utf8"));
  } catch (error) {
    throw new UsageError(error?.code === "ENOENT" ? `--config: there is no file ${file}` : `--config: ${file} cannot be read: ${error instanceof Error ? error.message : String(error)}`);
  }
  if (!config || typeof config !== "object" || Array.isArray(config)) throw new UsageError(`${file} must hold a JSON object`);
  const unknown = Object.keys(config).filter((key) => !CONFIG_KEYS.includes(key));
  if (unknown.length) throw new UsageError(`${file}: unknown settings ${unknown.join(", ")} (known: ${CONFIG_KEYS.join(", ")})`);
  return config;
}
