export const FILTERS = Object.freeze(["url", "json", "trim", "lower", "upper", "first-line", "truncate"]);
export const VARIABLES = Object.freeze(["input", "prev", "now", "today", "params", "steps", "secret"]);
export const NAME = /^[A-Za-z][A-Za-z0-9_-]{0,31}$/;
export const MAX_TRUNCATE = 100000;

const PLAIN = new Set(["input", "prev", "now", "today"]);
const SCOPED = new Set(["params", "steps", "secret"]);

const APPLY = {
  url: (text) => encodeURIComponent(text),
  json: (text) => JSON.stringify(text),
  trim: (text) => text.trim(),
  lower: (text) => text.toLowerCase(),
  upper: (text) => text.toUpperCase(),
  "first-line": (text) => text.split(/\r\n|\r|\n/, 1)[0] ?? "",
  truncate: (text, filter) => {
    const chars = Array.from(text);
    return chars.length <= filter.n ? text : chars.slice(0, filter.n).join("");
  },
};

function parseFilter(text) {
  const colon = text.indexOf(":");
  const name = colon === -1 ? text : text.slice(0, colon);
  const arg = colon === -1 ? null : text.slice(colon + 1);
  if (!FILTERS.includes(name)) return { error: `unknown filter "${name}"` };
  if (name !== "truncate") return arg === null ? { filter: { name } } : { error: `filter "${name}" takes no argument` };
  if (arg === null || !/^[1-9]\d*$/.test(arg) || Number(arg) > MAX_TRUNCATE) return { error: `truncate needs a whole number from 1 to ${MAX_TRUNCATE}, as truncate:<n>` };
  return { filter: { name, n: Number(arg) } };
}

function parseExpression(source) {
  const [head, ...rest] = source.split("|").map((piece) => piece.trim());
  const dot = head.indexOf(".");
  const root = dot === -1 ? head : head.slice(0, dot);
  const key = dot === -1 ? null : head.slice(dot + 1);
  let ref;
  if (PLAIN.has(root) && key === null) ref = { kind: root };
  else if (SCOPED.has(root) && key !== null && NAME.test(key)) ref = { kind: root, name: key };
  else return { error: `unknown variable "${head}"` };
  const filters = [];
  for (const text of rest) {
    const parsed = parseFilter(text);
    if (parsed.error) return parsed;
    filters.push(parsed.filter);
  }
  return { ref, filters };
}

export function parseTemplate(text) {
  const parts = [];
  const errors = [];
  if (typeof text !== "string") return { parts, errors: ["must be text"] };
  let at = 0;
  while (at < text.length) {
    const open = text.indexOf("{{", at);
    if (open === -1) {
      parts.push(text.slice(at));
      break;
    }
    if (open > at) parts.push(text.slice(at, open));
    const close = text.indexOf("}}", open + 2);
    if (close === -1) {
      errors.push(`"{{" at ${open} is never closed with "}}"`);
      break;
    }
    const source = text.slice(open + 2, close).trim();
    const parsed = parseExpression(source);
    if (parsed.error) errors.push(parsed.error);
    else parts.push({ ref: parsed.ref, filters: parsed.filters, source, offset: open });
    at = close + 2;
  }
  return { parts, errors };
}

export const hasTemplate = (text) => typeof text === "string" && text.includes("{{");

export function templateRefs(text) {
  return parseTemplate(text).parts.filter((part) => typeof part !== "string").map((part) => part.ref);
}

export const TYPED_VALUE_TAG = "__fuyuTypedValue";

function isTaggedTypedValue(value) {
  return Boolean(value && typeof value === "object" && !Array.isArray(value) && value[TYPED_VALUE_TAG] === true);
}

function asText(value) {
  if (value === undefined || value === null) return "";
  if (isTaggedTypedValue(value)) return typeof value.text === "string" ? value.text : asText(value.value);
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  return JSON.stringify(value);
}

function lookupRaw(ref, values) {
  if (!values || typeof values !== "object") return undefined;
  if (ref.name === undefined) return Object.hasOwn(values, ref.kind) ? values[ref.kind] : undefined;
  const group = Object.hasOwn(values, ref.kind) ? values[ref.kind] : null;
  if (!group || typeof group !== "object") return undefined;
  return Object.hasOwn(group, ref.name) ? group[ref.name] : undefined;
}

function lookup(ref, values) {
  return asText(lookupRaw(ref, values));
}

export function renderTemplate(text, values) {
  const { parts, errors } = parseTemplate(text);
  if (errors.length > 0) throw new Error(errors[0]);
  return parts
    .map((part) => (typeof part === "string" ? part : part.filters.reduce((value, filter) => APPLY[filter.name](value, filter), lookup(part.ref, values))))
    .join("");
}

export function renderValue(value, values) {
  if (typeof value === "string") {
    const { parts, errors } = parseTemplate(value);
    if (errors.length > 0) throw new Error(errors[0]);
    if (parts.length === 1 && typeof parts[0] !== "string" && parts[0].filters.length === 0) {
      const raw = lookupRaw(parts[0].ref, values);
      if (isTaggedTypedValue(raw) && raw.value !== undefined && typeof raw.value !== "string") return raw.value;
    }
    return renderTemplate(value, values);
  }
  if (Array.isArray(value)) return value.map((item) => renderValue(item, values));
  if (value && typeof value === "object") return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, renderValue(item, values)]));
  return value;
}
