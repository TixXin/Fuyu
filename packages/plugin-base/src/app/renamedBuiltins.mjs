import rawTable from "./renamed-builtins.json" with { type: "json" };

export const STAGE_ENV_VAR = "FUYU_BUILTIN_MIGRATION_STAGE";

function freezeSpec(oldId, entry) {
  const stage = entry?.stage === 2 ? 2 : entry?.stage === 3 ? 3 : 1;
  const requiredServices = Object.freeze(
    Array.isArray(entry?.requiredServices)
      ? entry.requiredServices.filter((item) => typeof item === "string" && item.trim() !== "")
      : [],
  );
  const shortcutSettings = entry?.shortcutSettings && typeof entry.shortcutSettings === "object" && !Array.isArray(entry.shortcutSettings)
    ? Object.freeze({ ...entry.shortcutSettings })
    : null;
  return Object.freeze({
    oldId,
    target: String(entry.target),
    stage,
    requiredServices,
    ...(shortcutSettings ? { shortcutSettings } : {}),
  });
}

function parseTable(raw) {
  const entries = raw?.renamed && typeof raw.renamed === "object" && !Array.isArray(raw.renamed) ? raw.renamed : {};
  const specs = {};
  const map = {};
  for (const [oldId, entry] of Object.entries(entries)) {
    if (!oldId || typeof entry?.target !== "string" || !entry.target.trim()) continue;
    const spec = freezeSpec(oldId, entry);
    specs[oldId] = spec;
    map[oldId] = spec.target;
  }
  return { specs: Object.freeze(specs), map: Object.freeze(map) };
}

const parsed = parseTable(rawTable);
export const APP_RENAMED_SPECS = parsed.specs;
export const APP_RENAMED = parsed.map;
