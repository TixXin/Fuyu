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

export function ensureTargetInPluginsYml(ymlFile, info, { targetId, disabled = false }) {
  if (!info.intact) return false;
  if (info.target) return true;
  if (info.isJson) {
    const arr = info.raw.trim() ? JSON.parse(info.raw) : [];
    arr.push({
      id: targetId,
      source: "market",
      official: true,
      ...(disabled ? { disabled: true } : {}),
    });
    writeFileAtomicSync(ymlFile, `${JSON.stringify(arr, null, 2)}\n`);
    return true;
  }
  const eol = info.raw.includes("\r\n") ? "\r\n" : "\n";
  const baseLines = info.raw
    .split(/\r?\n/)
    .filter((line, idx, all) => !(line.trim() === "[]" && all.every((l) => !l.trim() || l.trim() === "[]" || l.trim().startsWith("#"))));
  while (baseLines.length > 0 && baseLines[baseLines.length - 1] === "") baseLines.pop();
  const block = [
    `- id: ${JSON.stringify(targetId)}`,
    "  source: market",
    "  official: true",
    ...(disabled ? ["  disabled: true"] : []),
  ];
  const nextText = [...baseLines, ...block].join(eol) + eol;
  writeFileAtomicSync(ymlFile, nextText);
  return true;
}
