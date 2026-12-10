import { pickText } from "./gate.mjs";
import { inputMatches } from "./match.mjs";

export const CLIPBOARD_PREFIX = "action:";
export const CLIPBOARD_ORDER = 500;
const CLIPBOARD_SURFACES = ["clipboard", "selection"];
const PLATFORM = { win32: "windows", darwin: "macos" };

export const langOf = (locale) => (locale === "en" ? "en" : "zh-CN");

export function availableHere(doc, platform = process.platform) {
  return !Array.isArray(doc.platforms) || doc.platforms.includes(PLATFORM[platform] ?? platform);
}

export function commandIdOf(doc, summary) {
  if (doc.keybinding === undefined && !summary.surfaces.includes("hotkey")) return null;
  return `${summary.input === "text" ? "text" : "run"}:${doc.id}`;
}

export function commandTitleOf(doc) {
  return { "zh-CN": `动作：${pickText(doc.title, "zh-CN")}`, en: `Action: ${pickText(doc.title, "en")}` };
}

export function clipboardSpecOf(doc, summary, run) {
  const surfaces = summary.surfaces.filter((surface) => CLIPBOARD_SURFACES.includes(surface));
  if (summary.input !== "text" || surfaces.length === 0) return null;
  return {
    id: `${CLIPBOARD_PREFIX}${doc.id}`,
    label: (locale) => pickText(doc.title, langOf(locale)),
    ...(doc.description === undefined ? {} : { note: (locale) => pickText(doc.description, langOf(locale)) }),
    icon: "wand",
    group: "entry",
    keywords: doc.keywords ?? [],
    order: CLIPBOARD_ORDER,
    surfaces,
    match: (item) => item?.kind === "text" && item.masked !== true && inputMatches(doc.accepts, item.text ?? ""),
    run: (context) => run(doc.id, context),
  };
}

export function entryOf(record) {
  return {
    id: record.doc.id,
    doc: record.doc,
    summary: record.summary,
    available: record.available,
    enabled: !record.disabled && !record.revoked,
    imported: record.imported ?? null,
    revoked: record.revoked ?? null,
    missingSecrets: record.missing ?? [],
    command: record.command,
  };
}
