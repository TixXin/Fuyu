import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { serviceError } from "./services.mjs";

export const WINDOW_RULES_FILE = "window-rules.json";
export const MAX_WINDOWS_PER_PLUGIN = 8;
export const MAX_WINDOWS_TOTAL = 24;

export const DEFAULT_RULES = Object.freeze({
  disallowAlwaysOnTop: false,
  disallowClickThrough: false,
  hideAll: false,
});

export function readRulesFile(file) {
  try {
    const parsed = JSON.parse(readFileSync(file, "utf8"));
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const clean = {};
    for (const [id, raw] of Object.entries(parsed)) {
      if (!raw || typeof raw !== "object" || Array.isArray(raw)) continue;
      clean[id] = {
        disallowAlwaysOnTop: raw.disallowAlwaysOnTop === true,
        disallowClickThrough: raw.disallowClickThrough === true,
        hideAll: raw.hideAll === true,
      };
    }
    return clean;
  } catch {
    return {};
  }
}

export function writeRulesFile(file, rules) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, `${JSON.stringify(rules, null, 2)}\n`);
}

export function normalizeLayer(value, fallback = "normal") {
  if (value === undefined) return fallback;
  if (value === "normal" || value === "desktop") return value;
  throw serviceError("bad-params", 'window layer must be "normal" or "desktop"');
}

export function normalizeOwnerWidgetInstanceId(value) {
  if (value === undefined || value === null) return null;
  if (typeof value !== "string" || value.trim() === "") {
    throw serviceError("bad-params", "ownerWidgetInstanceId must be a non-empty string");
  }
  return value.trim();
}

export function applyGuardrails(desired, rules) {
  return {
    ...desired,
    alwaysOnTop: desired.layer === "desktop" || rules.disallowAlwaysOnTop ? false : Boolean(desired.alwaysOnTop),
    clickThrough: rules.disallowClickThrough ? false : Boolean(desired.clickThrough),
    visible: rules.hideAll ? false : Boolean(desired.visible),
    focusable: desired.layer === "desktop" ? false : desired.focusable !== false,
  };
}

export function followUser(record, event) {
  if (event.type === "moved" && Number.isFinite(event.x) && Number.isFinite(event.y)) {
    record.desired.x = record.state.x = event.x;
    record.desired.y = record.state.y = event.y;
  }
  if (event.type === "resized" && event.width > 0 && event.height > 0) {
    record.desired.width = record.state.width = event.width;
    record.desired.height = record.state.height = event.height;
  }
}
