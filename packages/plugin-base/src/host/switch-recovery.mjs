import { readFileSync } from "node:fs";
import { join } from "node:path";

export const SWITCHES_FILE = "builtin-switches.json";
const SWITCHES_VERSION = 1;
const NAME = /^[A-Za-z0-9@/._-]+$/;
const ENTRY = /^-(?:[ \t]|$)/;

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const isScalar = (value) => ["string", "number", "boolean"].includes(typeof value);

export function isBlankList(content) {
  return content.split(/\r?\n/).every((line) => !line.trim() || line.trim().startsWith("#"));
}

export function splitYamlBlocks(content) {
  const preamble = [];
  const blocks = [];
  for (const [index, line] of content.split(/\r?\n/).entries()) {
    const current = blocks.at(-1);
    if (ENTRY.test(line)) blocks.push({ startLine: index + 1, lines: [line] });
    else if (current) current.lines.push(line);
    else if (!line.trim() || line.trim().startsWith("#")) preamble.push(line);
    else return null;
  }
  return blocks.length > 0 ? { preamble, blocks } : null;
}

function flagOf(value) {
  if (typeof value === "boolean") return value;
  if (typeof value !== "string") return null;
  return /^(?:true|True|TRUE)$/.test(value) ? true : /^(?:false|False|FALSE)$/.test(value) ? false : null;
}

function lineValue(lines, key) {
  const found = lines.map((line) => new RegExp(`^(?:- |  )${key}:(?: +(.*))?$`).exec(line)).filter(Boolean).at(-1);
  if (!found) return undefined;
  const value = (found[1] ?? "").replace(/(?:^| )#.*$/, "").trim();
  return /^(["']).*\1$/.test(value) && value.length > 1 ? value.slice(1, -1) : value;
}

export function salvageBlock(lines) {
  const id = lineValue(lines, "id");
  const disabled = flagOf(lineValue(lines, "disabled"));
  return { id: typeof id === "string" && NAME.test(id) ? id : null, enabled: disabled === null ? null : !disabled };
}

export function readSwitches({ entries, broken = [], corrupt = false, skipped = 0, builtinIds }) {
  const found = {};
  let certain = !corrupt || broken.length > 0;
  for (const block of broken) {
    if (!block.id) certain = false;
    else if (builtinIds.has(block.id)) found[block.id] = { enabled: block.enabled, config: null };
  }
  for (const entry of Array.isArray(entries) ? entries : []) {
    if (!isObject(entry) || (entry.id !== undefined && !["string", "number"].includes(typeof entry.id))) certain = false;
    else if (builtinIds.has(entry.id)) {
      const disabled = entry.disabled === undefined ? false : flagOf(entry.disabled);
      found[entry.id] = { enabled: disabled === null ? null : !disabled, config: isObject(entry.config) ? entry.config : {} };
    }
  }
  return { intact: !corrupt && broken.length === 0 && skipped === 0, certain, found };
}

export function loadSwitches(dir) {
  try {
    const saved = JSON.parse(readFileSync(join(dir, SWITCHES_FILE), "utf8"));
    return saved?.version === SWITCHES_VERSION && isObject(saved.plugins) ? saved.plugins : {};
  } catch {
    return {};
  }
}

export function mergeKnown(remembered, saved) {
  const ids = new Set([...Object.keys(remembered ?? {}), ...Object.keys(saved)]);
  return Object.fromEntries(
    [...ids].map((id) => [id, { enabled: (saved[id] ?? remembered[id]).enabled === true, config: { ...remembered?.[id]?.config, ...saved[id]?.config } }]),
  );
}

export function settleSwitches(plugins, reading, known) {
  return Object.fromEntries(
    plugins.map(({ id, kind, guarded, defaultOff, offWhenUnread = [] }) => {
      const found = reading.found[id];
      const absent = !found && reading.intact;
      const before = known[id];
      const enabled =
        kind === "essential" || (found?.enabled ?? (absent ? true : (before?.enabled ?? ((!found && reading.certain) || !(guarded || defaultOff)))));
      const unread = !before && (found ? !found.config : !reading.intact && !reading.certain);
      const fallback = unread ? Object.fromEntries(offWhenUnread.map((key) => [key, false])) : (before?.config ?? {});
      return [id, { enabled, config: found?.config ?? (absent ? {} : fallback) }];
    }),
  );
}

export function sameSwitches(one, two) {
  const plain = (switches) => JSON.stringify(Object.keys(switches).sort().map((id) => [id, switches[id].enabled, Object.entries(scalarsOf(switches[id].config)).sort(([a], [b]) => (a < b ? -1 : 1))]));
  return plain(one) === plain(two);
}

export function scalarsOf(config) {
  return Object.fromEntries(Object.entries(config ?? {}).filter(([, value]) => isScalar(value)));
}

export function withSwitches(entries, switches) {
  const written = new Map();
  const rest = [];
  for (const entry of entries) {
    if (Object.hasOwn(switches, entry.id ?? "")) written.set(entry.id, entry);
    else rest.push(entry);
  }
  const settled = Object.entries(switches).map(([id, { enabled, config }]) => {
    const { disabled: _disabled, config: _config, ...kept } = written.get(id) ?? { id };
    return { ...kept, ...(enabled ? {} : { disabled: true }), ...(Object.keys(config).length > 0 ? { config } : {}) };
  });
  return [...settled, ...rest];
}

export function reportOf(content, reading) {
  const found = Object.entries(reading.found).map(([id, item]) => [id, { enabled: item.enabled, config: item.config && scalarsOf(item.config) }]);
  return { content, intact: reading.intact, certain: reading.certain, found: Object.fromEntries(found) };
}
