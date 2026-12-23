export const SCHEMA_DEPTH_MAX = 32;
export const SCHEMA_MAX = 6000;
const SCHEMA_RAW_MAX = 64_000;
const SCHEMA_TEXT_MAX = 500;
const SCHEMA_KEY_MAX = 80;
const HIDDEN = /[\p{C}\p{Default_Ignorable_Code_Point}\u2800]/gu;
const JOINING = /(?<=\p{Emoji})\ufe0f|(?<=[\p{Extended_Pictographic}\p{Emoji_Modifier}\ufe0f])\u200d(?=\p{Extended_Pictographic})|(?<=[\p{L}\p{M}])(?<![A-Za-z])[\u200c\u200d](?=[\p{L}\p{M}])(?![A-Za-z])/gu;
const LAYOUT = /[\t\n\r]/g;
const NOTHING = /(?!)/g;
const PROSE = new Set(["title", "description", "$comment"]);
const DATA = new Set(["enum", "const", "default", "examples"]);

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

export class RefusedText extends TypeError {}

const codePoint = (character) => `U+${character.codePointAt(0).toString(16).toUpperCase().padStart(4, "0")}`;

function hiddenIn(text, allowed) {
  const found = text.replace(JOINING, "").replace(allowed, "").match(HIDDEN);
  return found ? codePoint(found[0]) : null;
}

function exact(text, where) {
  const hidden = hiddenIn(text, LAYOUT);
  if (hidden) throw new RefusedText(`${where} holds the hidden or control character ${hidden}; an agent has to send this text exactly as the tool compares it, so take the character out`);
  if (text.length > SCHEMA_TEXT_MAX) throw new RefusedText(`${where} is longer than ${SCHEMA_TEXT_MAX} characters and cannot be cut without changing what it means`);
  return text;
}

function exactName(name, where) {
  const hidden = hiddenIn(name, NOTHING);
  if (hidden) throw new RefusedText(`${where} has a name with the hidden or control character ${hidden}; take the character out`);
  if (name.length > SCHEMA_KEY_MAX) throw new RefusedText(`${where} has a name longer than ${SCHEMA_KEY_MAX} characters (${name.slice(0, 20)}…)`);
  return name;
}

function checkSchema(value, where, depth, data) {
  if (depth > SCHEMA_DEPTH_MAX) throw new RefusedText(`${where.slice(0, 60)}… is nested more than ${SCHEMA_DEPTH_MAX} levels deep`);
  if (typeof value === "string") return exact(value, where);
  if (Array.isArray(value)) return value.map((item, at) => checkSchema(item, `${where}[${at}]`, depth + 1, data));
  if (value === null || typeof value !== "object") return value;
  return Object.fromEntries(
    Object.entries(value).map(([name, item]) => {
      exactName(name, where);
      if (!data && PROSE.has(name) && typeof item === "string") return [name, agentLine(item, SCHEMA_TEXT_MAX)];
      return [name, checkSchema(item, `${where}.${name}`, depth + 1, data || DATA.has(name))];
    }),
  );
}

export function agentSchema(schema, where = "inputSchema") {
  let text;
  try {
    text = JSON.stringify(schema);
  } catch {
    throw new TypeError(`${where} must be plain JSON`);
  }
  const tooLarge = () => new RefusedText(`${where} is larger than ${SCHEMA_MAX} characters`);
  if (text.length > SCHEMA_RAW_MAX) throw tooLarge();
  const checked = checkSchema(JSON.parse(text), where, 1, false);
  if (JSON.stringify(checked).length > SCHEMA_MAX) throw tooLarge();
  return checked;
}
