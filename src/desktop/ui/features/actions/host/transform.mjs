import { TRANSFORM_REGEX_TIMEOUT_MS, inSandbox } from "./match.mjs";

export function stepError(code, message) {
  return Object.assign(new Error(message), { code, isStep: true });
}

export function asText(value) {
  if (value === undefined || value === null) return "";
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  return JSON.stringify(value);
}

export function jsonAt(value, path) {
  let current = value;
  for (const key of path.split(".")) {
    if (Array.isArray(current) && /^\d+$/.test(key) && Number(key) < current.length) current = current[Number(key)];
    else if (current && typeof current === "object" && !Array.isArray(current) && Object.hasOwn(current, key)) current = current[key];
    else throw stepError("not-found", `nothing at ${path} (stopped at "${key}")`);
  }
  return current;
}

export function parseJson(text) {
  try {
    return JSON.parse(text);
  } catch (error) {
    throw stepError("bad-input", `not JSON: ${error.message}`);
  }
}

function regexRun(code, values) {
  try {
    return inSandbox(code, values, TRANSFORM_REGEX_TIMEOUT_MS);
  } catch (error) {
    if (error?.code === "ERR_SCRIPT_EXECUTION_TIMEOUT") throw stepError("timeout", `the pattern took longer than ${TRANSFORM_REGEX_TIMEOUT_MS} ms`);
    throw stepError("bad-input", String(error?.message ?? error));
  }
}

function decodeBase64(text) {
  const clean = text.replace(/\s+/g, "").replace(/-/g, "+").replace(/_/g, "/");
  if (!/^[A-Za-z0-9+/]*={0,2}$/.test(clean) || clean.replace(/=+$/, "").length % 4 === 1) throw stepError("bad-input", "not Base64");
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(Buffer.from(clean, "base64"));
  } catch {
    throw stepError("bad-input", "the Base64 is not UTF-8 text");
  }
}

const pad = (value, size = 2) => String(value).padStart(size, "0");

export function localDate(date) {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

export function localDateTime(date) {
  return `${localDate(date)} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

function timestampToDate(text, unit = "auto") {
  const trimmed = text.trim();
  if (!/^-?\d+(?:\.\d+)?$/.test(trimmed)) throw stepError("bad-input", "not a timestamp");
  const number = Number(trimmed);
  const ms = unit === "ms" || (unit === "auto" && Math.abs(number) >= 1e11) ? number : number * 1000;
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) throw stepError("bad-input", "the timestamp is out of range");
  return localDateTime(date);
}

const PLAIN_DATE = /^(\d{4})[-/](\d{1,2})[-/](\d{1,2})(?:[ T](\d{1,2})(:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:?\d{2})?))?$/;

function dateToTimestamp(text, unit = "s") {
  const trimmed = text.trim();
  const found = PLAIN_DATE.exec(trimmed);
  const [, year, month, day, hour = "0", rest = ":00"] = found ?? [];
  const ms = Date.parse(found ? `${year}-${pad(month)}-${pad(day)}T${pad(hour)}${rest}` : trimmed);
  if (Number.isNaN(ms)) throw stepError("bad-input", "not a date");
  return String(unit === "ms" ? ms : Math.floor(ms / 1000));
}

export function transformText(step, text, replacement = "") {
  switch (step.op) {
    case "trim":
      return text.trim();
    case "upper":
      return text.toUpperCase();
    case "lower":
      return text.toLowerCase();
    case "template":
      return text;
    case "url-encode":
      return encodeURIComponent(text);
    case "url-decode":
      try {
        return decodeURIComponent(text.replace(/\+/g, " "));
      } catch {
        throw stepError("bad-input", "not URL-encoded text");
      }
    case "base64-encode":
      return Buffer.from(text, "utf8").toString("base64");
    case "base64-decode":
      return decodeBase64(text);
    case "json-format":
      return JSON.stringify(parseJson(text), null, 2);
    case "json-get":
      return asText(jsonAt(parseJson(text), step.path));
    case "replace":
      return asText(regexRun("t.replace(new RegExp(p, f), r)", { t: text, p: step.pattern, f: step.ignoreCase ? "gi" : "g", r: replacement }));
    case "extract": {
      const found = regexRun("(() => { const m = new RegExp(p, f).exec(t); return m === null ? null : m[g] ?? ''; })()", { t: text, p: step.pattern, f: step.ignoreCase ? "i" : "", g: step.group ?? 0 });
      if (found === null) throw stepError("no-match", "the pattern found nothing");
      return asText(found);
    }
    case "timestamp-to-date":
      return timestampToDate(text, step.unit);
    case "date-to-timestamp":
      return dateToTimestamp(text, step.unit);
    default:
      throw stepError("bad-input", `unknown transform ${step.op}`);
  }
}
