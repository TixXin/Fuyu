import { TYPED_VALUE_TAG } from "../../../../../../packages/plugin-market/src/actions/index.mjs";
import { regexTest } from "./match.mjs";
import { asText } from "./transform.mjs";

const SEMANTIC_TYPE_RE = /^(?:text\/plain|text\/markdown|url|file|files|image|json|json\/[a-z][a-z0-9._-]{0,63})$/;

const INPUT_KIND_MAP = {
  text: "text/plain",
  url: "url",
  file: "file",
  files: "files",
  image: "image",
  json: "json",
};

export function isTypedValue(value) {
  return Boolean(value && typeof value === "object" && !Array.isArray(value) && value[TYPED_VALUE_TAG] === true);
}

export function createTypedValue(kind, value, text = undefined) {
  return {
    [TYPED_VALUE_TAG]: true,
    kind,
    text: typeof text === "string" ? text : asText(value),
    value,
  };
}

export function publicTypedValue(tv) {
  if (!isTypedValue(tv)) return null;
  return { kind: tv.kind, text: tv.text, value: tv.value };
}

export function unwrapTypedValue(value) {
  return isTypedValue(value) ? value.value : value;
}

export function inputKindFor(doc) {
  const input = doc?.accepts?.input;
  return INPUT_KIND_MAP[input] ?? "text/plain";
}

function isPayloadObject(raw) {
  return Boolean(raw && typeof raw === "object" && !Array.isArray(raw) && typeof raw.type === "string" && SEMANTIC_TYPE_RE.test(raw.type));
}

function payloadText(payload) {
  if (typeof payload.text === "string") return payload.text;
  if (typeof payload.url === "string") return payload.url;
  if (typeof payload.path === "string") return payload.path;
  if (Array.isArray(payload.paths)) return payload.paths.join("\n");
  if (payload.data !== undefined) return asText(payload.data);
  return asText(payload);
}

export function toTypedValue(raw, fallbackKind = "text/plain") {
  if (isTypedValue(raw)) return raw;
  if (isPayloadObject(raw)) return createTypedValue(raw.type, raw, payloadText(raw));
  if (raw !== null && typeof raw === "object") return createTypedValue("json", raw, asText(raw));
  return createTypedValue(fallbackKind, raw, asText(raw));
}

export function resolveRef(from, values) {
  if (from === "input") return values.input;
  if (from === "prev") return values.prev;
  if (typeof from === "string" && from.startsWith("steps.")) {
    const id = from.slice(6);
    return values.steps && Object.hasOwn(values.steps, id) ? values.steps[id] : undefined;
  }
  return undefined;
}

export function evaluateBranchWhen(when, values, renderFn) {
  const target = when.from !== undefined ? resolveRef(when.from, values) : values.prev !== undefined ? values.prev : values.input;
  const typed = isTypedValue(target);
  const val = typed ? target.value : target;
  const text = typed ? target.text : asText(target);
  const kind = typed ? target.kind : val !== null && typeof val === "object" ? "json" : "text/plain";
  if (when.exists !== undefined) {
    const exists = val !== undefined && val !== null;
    if (exists !== when.exists) return false;
  }
  if (when.notEmpty !== undefined) {
    const nonEmpty =
      text.trim() !== "" ||
      (Array.isArray(val) && val.length > 0) ||
      (val !== null && typeof val === "object" && !Array.isArray(val) && Object.keys(val).length > 0);
    if (nonEmpty !== when.notEmpty) return false;
  }
  if (when.kind !== undefined) {
    const kindMatch = kind === when.kind || (when.kind === "json" && typeof kind === "string" && kind.startsWith("json/"));
    if (!kindMatch) return false;
  }
  if (when.contains !== undefined) {
    const needle = renderFn(when.contains, values);
    if (!text.includes(needle)) return false;
  }
  if (when.equals !== undefined) {
    if (typeof when.equals === "string") {
      if (text !== renderFn(when.equals, values)) return false;
    } else if (val !== when.equals) {
      return false;
    }
  }
  if (when.matches !== undefined) {
    if (!regexTest(when.matches, text)) return false;
  }
  return true;
}
