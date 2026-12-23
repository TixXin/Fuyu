export const SCHEMA_DEPTH_MAX = 32;
export const SCHEMA_MAX = 6000;
const SCHEMA_RAW_MAX = 64_000;
const SCHEMA_TEXT_MAX = 500;
const SCHEMA_KEY_MAX = 80;
const HIDDEN = /[\p{C}\p{Default_Ignorable_Code_Point}\u2800]/gu;
const PROSE = new Set(["title", "description", "$comment"]);

export function cutText(text, max, mark = "") {
  if (text.length <= max) return text.toWellFormed();
  return `${text.slice(0, max - mark.length).replace(/[\ud800-\udbff]$/, "")}${mark}`.toWellFormed();
}

export function visibleText(text) {
  return text.replace(/\p{Cc}/gu, " ").replace(HIDDEN, "");
}

export function agentLine(text, max) {
  return cutText(visibleText(text).replace(/\s+/g, " ").trim(), max, "…");
}

function cleanSchema(value, depth, name) {
  if (depth > SCHEMA_DEPTH_MAX) throw new TypeError(`is nested more than ${SCHEMA_DEPTH_MAX} levels deep`);
  if (typeof value === "string") return PROSE.has(name) ? agentLine(value, SCHEMA_TEXT_MAX) : cutText(visibleText(value), SCHEMA_TEXT_MAX);
  if (Array.isArray(value)) return value.map((item) => cleanSchema(item, depth + 1, null));
  if (value === null || typeof value !== "object") return value;
  return Object.fromEntries(Object.entries(value).map(([key, item]) => [cutText(visibleText(key), SCHEMA_KEY_MAX), cleanSchema(item, depth + 1, key)]));
}

export function agentSchema(schema) {
  let text;
  try {
    text = JSON.stringify(schema);
  } catch {
    throw new TypeError("must be plain JSON");
  }
  if (text.length > SCHEMA_RAW_MAX) throw new TypeError(`is larger than ${SCHEMA_MAX} characters`);
  const clean = cleanSchema(JSON.parse(text), 1, null);
  if (JSON.stringify(clean).length > SCHEMA_MAX) throw new TypeError(`is larger than ${SCHEMA_MAX} characters`);
  return clean;
}
