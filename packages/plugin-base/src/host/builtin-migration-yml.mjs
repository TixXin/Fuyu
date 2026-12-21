import { readFileSync } from "node:fs";
import { writeFileAtomicSync } from "./atomic-write.mjs";
import { scalarsOf, splitYamlBlocks } from "./switch-recovery.mjs";

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

function unquoteScalar(raw) {
  const trimmed = raw.replace(/(?:^| )#.*$/, "").trim();
  if (!trimmed) return "";
  if ((trimmed.startsWith('"') && trimmed.endsWith('"')) || (trimmed.startsWith("'") && trimmed.endsWith("'"))) {
    if (trimmed.startsWith('"')) {
      try {
        return JSON.parse(trimmed);
      } catch {
        return trimmed.slice(1, -1);
      }
    }
    return trimmed.slice(1, -1);
  }
  if (/^(?:true|True|TRUE)$/.test(trimmed)) return true;
  if (/^(?:false|False|FALSE)$/.test(trimmed)) return false;
  if (/^-?(?:0|[1-9]\d*)(?:\.\d+)?$/.test(trimmed)) return Number(trimmed);
  return trimmed;
}

function parseBlockFields(lines) {
  const top = {};
  const config = {};
  let inConfig = false;
  for (const line of lines) {
    const topMatch = /^(?:- |  )([A-Za-z0-9_-]+):(?:\s*(.*))?$/.exec(line);
    if (topMatch) {
      const [, key, rest = ""] = topMatch;
      inConfig = key === "config" && rest.trim() === "";
      if (!inConfig) top[key] = unquoteScalar(rest);
      continue;
    }
    if (inConfig) {
      const cfgMatch = /^    ([A-Za-z0-9_.-]+):\s*(.+)$/.exec(line);
      if (cfgMatch) config[cfgMatch[1]] = unquoteScalar(cfgMatch[2]);
      else if (line.trim() && !line.trim().startsWith("#")) inConfig = false;
    }
  }
  return { top, config };
}

export function readYamlMigrationInfo(ymlFile, oldId, targetId) {
  let raw = "";
  try {
    raw = readFileSync(ymlFile, "utf8");
  } catch (error) {
    if (error?.code === "ENOENT") return { intact: true, raw: "", old: null, target: null };
    return { intact: false, raw: "", old: null, target: null };
  }
  const trimmed = raw.trim();
  if (!trimmed || trimmed === "[]") return { intact: true, raw, old: null, target: null };
  if (trimmed.startsWith("[")) {
    try {
      const arr = JSON.parse(raw);
      if (!Array.isArray(arr)) return { intact: false, raw, old: null, target: null };
      const oldEntry = arr.find((item) => isObject(item) && item.id === oldId) ?? null;
      const targetEntry = arr.find((item) => isObject(item) && item.id === targetId) ?? null;
      return {
        intact: true,
        isJson: true,
        raw,
        old: oldEntry ? { disabled: oldEntry.disabled === true, config: scalarsOf(oldEntry.config) } : null,
        target: targetEntry ? {
          source: targetEntry.source ?? null,
          official: targetEntry.official === true,
          verified: targetEntry.verified === true,
          unreviewed: targetEntry.unreviewed === true,
          trusted: targetEntry.trusted === true,
          disabled: targetEntry.disabled === true,
        } : null,
      };
    } catch {
      return { intact: false, raw, old: null, target: null };
    }
  }
  const split = splitYamlBlocks(raw);
  if (!split) return { intact: false, raw, old: null, target: null };
  let old = null;
  let target = null;
  for (const block of split.blocks) {
    const parsed = parseBlockFields(block.lines);
    if (parsed.top.id === oldId) {
      old = { disabled: parsed.top.disabled === true, config: scalarsOf(parsed.config), lines: [...block.lines] };
    } else if (parsed.top.id === targetId) {
      target = {
        source: typeof parsed.top.source === "string" ? parsed.top.source : null,
        official: parsed.top.official === true,
        verified: parsed.top.verified === true,
        unreviewed: parsed.top.unreviewed === true,
        trusted: parsed.top.trusted === true,
        disabled: parsed.top.disabled === true,
      };
    }
  }
  return { intact: true, isJson: false, raw, old, target };
}

const DISABLED_LINE = /^(- | {2})disabled:/;

function blockLinesWithSwitch(lines, disabled) {
  const at = lines.findIndex((line) => DISABLED_LINE.test(line));
  const next = [...lines];
  if (disabled) {
    if (at >= 0) next[at] = `${DISABLED_LINE.exec(lines[at])[1]}disabled: true`;
    else next.splice(1, 0, "  disabled: true");
  } else if (at >= 0) {
    if (lines[at].startsWith("- ")) next[at] = "- disabled: false";
    else next.splice(at, 1);
  }
  return next;
}

function writeJsonSwitch(ymlFile, raw, id, disabled) {
  const arr = JSON.parse(raw);
  if (!Array.isArray(arr)) throw new Error("plugins.yml is not a list of entries");
  const found = arr.find((item) => isObject(item) && item.id === id);
  if (found) {
    if ((found.disabled === true) === disabled) return false;
    if (disabled) found.disabled = true;
    else delete found.disabled;
  } else if (disabled) {
    arr.push({ id, disabled: true });
  } else {
    return false;
  }
  writeFileAtomicSync(ymlFile, `${JSON.stringify(arr, null, 2)}\n`);
  return true;
}

export function writeEntryDisabled(ymlFile, id, disabled) {
  let raw = "";
  try {
    raw = readFileSync(ymlFile, "utf8");
  } catch (error) {
    if (error?.code !== "ENOENT") throw error;
  }
  const trimmed = raw.trim();
  if (trimmed.startsWith("[") && trimmed !== "[]") return writeJsonSwitch(ymlFile, raw, id, disabled);
  const eol = raw.includes("\r\n") ? "\r\n" : "\n";
  const label = /^[A-Za-z0-9._-]+$/.test(id) ? id : JSON.stringify(id);
  const split = splitYamlBlocks(raw);
  const lines = split ? [...split.preamble, ...split.blocks.flatMap((block) => block.lines)] : raw.split(/\r?\n/).filter((line) => line.trim() !== "[]");
  if (!split && lines.some((line) => line.trim() && !line.trim().startsWith("#"))) throw new Error("plugins.yml is not a plain list of entries");
  const block = split?.blocks.find((item) => parseBlockFields(item.lines).top.id === id);
  if (block) {
    const updated = blockLinesWithSwitch(block.lines, disabled);
    if (updated.join("\n") === block.lines.join("\n")) return false;
    const start = split.preamble.length + split.blocks.slice(0, split.blocks.indexOf(block)).reduce((sum, item) => sum + item.lines.length, 0);
    lines.splice(start, block.lines.length, ...updated);
  } else if (disabled) {
    while (lines.length > 0 && lines[lines.length - 1] === "") lines.pop();
    lines.push(`- id: ${label}`, "  disabled: true", "");
  } else {
    return false;
  }
  writeFileAtomicSync(ymlFile, lines.join(eol));
  return true;
}
