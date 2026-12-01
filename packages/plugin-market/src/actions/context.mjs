import { LANGUAGES, isObject, isText } from "../fields.mjs";
import { hasTemplate, parseTemplate } from "./template.mjs";

export const MAX_REGEX = 200;
export const MAX_JSON_DEPTH = 8;

const join = (path, key) => (path === "" ? key : `${path}.${key}`);

export function createContext({ market }) {
  const errors = [];
  const warnings = [];
  const context = {
    market,
    errors,
    warnings,
    error: (path, message) => errors.push({ path, message }),
    warn: (path, message) => warnings.push({ path, message }),
    check(ok, path, message) {
      if (!ok) errors.push({ path, message });
      return ok;
    },
    unknown(object, known, path) {
      for (const key of Object.keys(object)) {
        if (!known.includes(key)) warnings.push({ path: join(path, key), message: "is not a field this version knows, so it is ignored" });
      }
    },
  };
  return context;
}

export function isLocalText(value, market) {
  if (market) return isObject(value) && LANGUAGES.every((language) => isText(value[language]));
  if (isText(value)) return true;
  if (!isObject(value)) return false;
  const keys = Object.keys(value);
  return keys.length > 0 && keys.every((key) => LANGUAGES.includes(key) && isText(value[key]));
}

export function checkLocalText(context, value, path) {
  return context.check(isLocalText(value, context.market), path, context.market ? "needs zh-CN and en" : "must be text, or zh-CN and en");
}

export function checkFixed(context, value, path, what = "text") {
  if (!context.check(isText(value), path, `must be ${what}`)) return false;
  return context.check(!hasTemplate(value), path, "must be written out; {{…}} is not allowed here");
}

export function checkTemplate(context, scope, value, path, { secret = false } = {}) {
  if (!context.check(typeof value === "string", path, "must be text")) return;
  const { parts, errors } = parseTemplate(value);
  errors.forEach((message) => context.error(path, message));
  for (const part of parts) {
    if (typeof part === "string") continue;
    const { kind, name } = part.ref;
    if (kind === "input") context.check(scope.input, path, 'uses {{input}}, but accepts.input is "none"');
    if (kind === "params") context.check(scope.params.has(name), path, `params.${name} is not one of the action's params`);
    if (kind === "prev") context.check(scope.prev, path, "{{prev}} needs an earlier step with an output");
    if (kind === "secret") context.check(secret, path, "{{secret.*}} is only allowed in an http step's header values and body");
    if (kind === "steps") {
      if (!scope.steps.has(name)) context.error(path, `steps.${name} must name an earlier step's id`);
      else context.check(scope.steps.get(name), path, `step "${name}" has no output`);
    }
  }
}

export function checkLocalTemplate(context, scope, value, path) {
  if (typeof value === "string") return checkTemplate(context, scope, value, path);
  if (!context.check(isObject(value) && LANGUAGES.every((language) => typeof value[language] === "string"), path, "must be text, or zh-CN and en")) return;
  context.unknown(value, LANGUAGES, path);
  LANGUAGES.forEach((language) => checkTemplate(context, scope, value[language], `${path}.${language}`));
}

export function checkJsonTemplate(context, scope, value, path, options, depth = 0) {
  if (!context.check(depth <= MAX_JSON_DEPTH, path, `is nested deeper than ${MAX_JSON_DEPTH} levels`)) return;
  if (typeof value === "string") return checkTemplate(context, scope, value, path, options);
  if (value === null || typeof value === "boolean") return;
  if (typeof value === "number") return void context.check(Number.isFinite(value), path, "must be a finite number");
  if (Array.isArray(value)) return value.forEach((item, i) => checkJsonTemplate(context, scope, item, `${path}[${i}]`, options, depth + 1));
  if (!context.check(isObject(value), path, "must be JSON")) return;
  for (const [key, item] of Object.entries(value)) {
    context.check(!hasTemplate(key), `${path}.${key}`, "a key must be written out; {{…}} is only allowed in values");
    checkJsonTemplate(context, scope, item, `${path}.${key}`, options, depth + 1);
  }
}

export function regexGroups(pattern) {
  return new RegExp(`${pattern}|`).exec("").length - 1;
}

export function checkRegex(context, value, path) {
  if (!context.check(typeof value === "string" && value !== "", path, "must be a regular expression")) return false;
  if (!context.check(value.length <= MAX_REGEX, path, `must be at most ${MAX_REGEX} characters`)) return false;
  try {
    return regexGroups(value) >= 0;
  } catch {
    context.error(path, "is not a valid regular expression");
    return false;
  }
}

export function checkInteger(context, value, path, min, max) {
  return context.check(Number.isSafeInteger(value) && value >= min && value <= max, path, `must be a whole number from ${min} to ${max}`);
}

export function checkBoolean(context, value, path) {
  return context.check(typeof value === "boolean", path, "must be true or false");
}
