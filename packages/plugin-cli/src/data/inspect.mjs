import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, sep } from "node:path";

export const PLUGIN_DATA_DIR = "data";
export const PLUGIN_CONFIG_FILE = "config.json";
export const SECRETS_INDEX = "plugin-secrets.json";
const SEGMENT = /^[A-Za-z0-9@_][A-Za-z0-9@._-]{0,127}$/;

export function pluginDataFolder(dataDir, id) {
  const parts = typeof id === "string" ? id.split("/") : [];
  const scoped = parts.length === 2 && parts[0].startsWith("@");
  if (!(parts.length === 1 || scoped) || !parts.every((part) => SEGMENT.test(part) && !/\.$/.test(part))) {
    throw new Error(`the plugin id ${JSON.stringify(id)} cannot name a data folder`);
  }
  return join(dataDir, PLUGIN_DATA_DIR, ...parts);
}

export function secretsIndexFile(dataDir) {
  return join(dirname(dataDir), SECRETS_INDEX);
}

function walk(root, dir = root, out = []) {
  for (const item of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, item.name);
    if (item.isDirectory()) walk(root, path, out);
    else if (item.isFile()) {
      const { size, mtimeMs } = statSync(path);
      out.push({ path: relative(root, path).split(sep).join("/"), size, modified: Math.round(mtimeMs) });
    }
  }
  return out;
}

function readJson(file) {
  try {
    return { value: JSON.parse(readFileSync(file, "utf8")) };
  } catch (error) {
    return existsSync(file) ? { error: error instanceof Error ? error.message : String(error) } : { value: null };
  }
}

export function secretNames(dataDir, id) {
  const { value } = readJson(secretsIndexFile(dataDir));
  const names = value && typeof value === "object" && !Array.isArray(value) && Array.isArray(value[id]) ? value[id] : [];
  return [...new Set(names.filter((name) => typeof name === "string" && name))].sort();
}

export function devEntryOf(ymlFile, id) {
  if (!existsSync(ymlFile)) return null;
  const escaped = id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const head = new RegExp(`^-\\s+id:\\s*(?:${escaped}|"${escaped}"|'${escaped}')\\s*$`);
  const block = [];
  let inside = false;
  for (const line of readFileSync(ymlFile, "utf8").replace(/\r\n/g, "\n").split("\n")) {
    if (line.startsWith("- ")) inside = head.test(line.trim());
    if (inside) block.push(line);
  }
  if (block.length === 0) return null;
  const field = (name) => {
    const line = block.find((item) => item.trimStart().startsWith(`${name}:`));
    if (!line) return null;
    const raw = line.slice(line.indexOf(":") + 1).trim();
    try {
      return raw.startsWith('"') ? JSON.parse(raw) : raw.replace(/^'|'$/g, "");
    } catch {
      return raw;
    }
  };
  return { source: field("source"), path: field("path"), disabled: field("disabled") === "true" };
}

export function inspectPluginData(dataDir, id) {
  const folder = pluginDataFolder(dataDir, id);
  const files = existsSync(folder) ? walk(folder).sort((a, b) => a.path.localeCompare(b.path)) : [];
  const settings = readJson(join(folder, PLUGIN_CONFIG_FILE));
  return {
    id,
    folder,
    exists: existsSync(folder),
    files,
    bytes: files.reduce((sum, file) => sum + file.size, 0),
    settings: settings.value ?? null,
    settingsError: settings.error ?? null,
    secrets: secretNames(dataDir, id),
    entry: devEntryOf(join(dataDir, "plugins.yml"), id),
  };
}

export function formatBytes(size) {
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`;
  return `${(size / 1024 / 1024).toFixed(1)} MB`;
}
