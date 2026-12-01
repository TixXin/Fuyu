import { PLATFORMS, isObject, isText, parseName } from "../fields.mjs";
import { isValidRange, isValidVersion } from "../semver.mjs";
import { checkBoolean, checkLocalText, checkRegex, createContext } from "./context.mjs";
import { checkStep } from "./steps.mjs";
import { NAME } from "./template.mjs";

export const ACTION_FORMAT = 1;
export const ACTION_SUFFIX = ".fuyu-action.json";
export const MAX_STEPS = 20;
export const MAX_PARAMS = 4;
export const MAX_ACTION_KEYWORDS = 16;
export const MAX_KEYWORD_LENGTH = 32;
export const MAX_SELECT_OPTIONS = 32;
export const INPUTS = Object.freeze(["none", "text"]);
export const MATCHES = Object.freeze(["url", "email", "number", "path", "json", "timestamp"]);
export const SURFACES = Object.freeze(["clipboard", "selection", "search", "island", "hotkey"]);
export const PARAM_TYPES = Object.freeze(["text", "number", "select", "boolean"]);

const LOCAL_ID = /^local\/[a-z0-9]{8}$/;
const LUCIDE = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
const ICON = /^(?:emoji:.{1,8}|text:.{1,3})$/u;
const TRIGGER = /^[^\s{}|]{1,16}$/u;
const TOP = ["format", "id", "version", "title", "description", "icon", "keywords", "keyword", "engines", "platforms", "accepts", "params", "surfaces", "keybinding", "steps"];
const TEXT_ONLY_SURFACES = ["clipboard", "selection"];

export function actionKind(id) {
  if (parseName(id) !== null) return "market";
  if (typeof id === "string" && LOCAL_ID.test(id)) return "local";
  return null;
}

export const inputOf = (doc) => (isObject(doc?.accepts) && doc.accepts.input === "text" ? "text" : "none");

export function surfacesOf(doc) {
  if (Array.isArray(doc?.surfaces)) return [...doc.surfaces];
  return inputOf(doc) === "text" ? ["selection", "clipboard", "search"] : ["search", "island"];
}

function checkAccepts(context, accepts) {
  if (!context.check(isObject(accepts), "accepts", 'must be an object like { "input": "text" }')) return;
  context.unknown(accepts, ["input", "match", "minLength", "maxLength"], "accepts");
  if (!context.check(INPUTS.includes(accepts.input), "accepts.input", `must be one of ${INPUTS.join(", ")}`)) return;
  const text = accepts.input === "text";
  for (const key of ["match", "minLength", "maxLength"]) {
    if (accepts[key] !== undefined) context.check(text, `accepts.${key}`, 'only applies when input is "text"');
  }
  if (!text) return;
  const match = accepts.match;
  if (isObject(match)) {
    context.unknown(match, ["regex"], "accepts.match");
    checkRegex(context, match.regex, "accepts.match.regex");
  } else if (match !== undefined) {
    context.check(MATCHES.includes(match), "accepts.match", `must be one of ${MATCHES.join(", ")} or { "regex": "…" }`);
  }
  const { minLength: min, maxLength: max } = accepts;
  if (min !== undefined) context.check(Number.isSafeInteger(min) && min >= 0, "accepts.minLength", "must be a whole number, 0 or more");
  if (max !== undefined) context.check(Number.isSafeInteger(max) && max >= 1, "accepts.maxLength", "must be a whole number, 1 or more");
  if (Number.isSafeInteger(min) && Number.isSafeInteger(max)) context.check(min <= max, "accepts.maxLength", "must not be less than minLength");
}

function checkParamDefault(context, param, path) {
  const value = param.default;
  if (param.type === "text") return context.check(typeof value === "string", path, "must be text");
  if (param.type === "number") return context.check(typeof value === "number" && Number.isFinite(value), path, "must be a number");
  if (param.type === "boolean") return checkBoolean(context, value, path);
  if (param.type === "select") return context.check(Array.isArray(param.options) && param.options.includes(value), path, "must be one of the options");
}

function checkParam(context, param, path, ids) {
  if (!context.check(isObject(param), path, "must be an object")) return;
  context.unknown(param, ["id", "label", "type", "options", "default", "remember"], path);
  if (context.check(typeof param.id === "string" && NAME.test(param.id), `${path}.id`, "must be a letter then letters, digits, _ or -, at most 32")) {
    context.check(!ids.has(param.id), `${path}.id`, `is used by another param`);
    ids.add(param.id);
  }
  checkLocalText(context, param.label, `${path}.label`);
  if (!context.check(PARAM_TYPES.includes(param.type), `${path}.type`, `must be one of ${PARAM_TYPES.join(", ")}`)) return;
  if (param.type === "select") {
    const options = param.options;
    const ok = Array.isArray(options) && options.length > 0 && options.length <= MAX_SELECT_OPTIONS && options.every(isText) && new Set(options).size === options.length;
    context.check(ok, `${path}.options`, `must list 1 to ${MAX_SELECT_OPTIONS} different options`);
  } else {
    context.check(param.options === undefined, `${path}.options`, 'only a "select" param has options');
  }
  if (param.default !== undefined) checkParamDefault(context, param, `${path}.default`);
  if (param.remember !== undefined) checkBoolean(context, param.remember, `${path}.remember`);
}

function checkSurfaces(context, surfaces, input) {
  const ok = Array.isArray(surfaces) && surfaces.length > 0 && surfaces.every((item) => SURFACES.includes(item)) && new Set(surfaces).size === surfaces.length;
  if (!context.check(ok, "surfaces", `must list some of ${SURFACES.join(", ")}, each once`)) return;
  surfaces.forEach((surface, i) => {
    if (input === "none") context.check(!TEXT_ONLY_SURFACES.includes(surface), `surfaces[${i}]`, `${surface} gives the action text, but accepts.input is "none"`);
    if (input === "text" && surface === "island") context.warn(`surfaces[${i}]`, "an island button gives no text, so {{input}} is empty there");
  });
}

function checkHeader(context, doc, kind) {
  context.check(doc.format === ACTION_FORMAT, "format", `must be ${ACTION_FORMAT}`);
  const market = kind === "market";
  if (market || doc.version !== undefined) context.check(isValidVersion(doc.version), "version", "must be a semver version");
  checkLocalText(context, doc.title, "title");
  if (market || doc.description !== undefined) checkLocalText(context, doc.description, "description");
  if (doc.icon !== undefined) {
    const ok = typeof doc.icon === "string" && (LUCIDE.test(doc.icon) || ICON.test(doc.icon));
    context.check(ok, "icon", "must be a lucide icon name, emoji:<emoji> or text:<1-3 characters>");
  }
  if (doc.keywords !== undefined) {
    const list = doc.keywords;
    const ok = Array.isArray(list) && list.length <= MAX_ACTION_KEYWORDS && list.every((word) => isText(word) && word.length <= MAX_KEYWORD_LENGTH);
    context.check(ok, "keywords", `must be a list of at most ${MAX_ACTION_KEYWORDS} words, each at most ${MAX_KEYWORD_LENGTH} characters`);
  }
  if (doc.keyword !== undefined) context.check(typeof doc.keyword === "string" && TRIGGER.test(doc.keyword), "keyword", "must be 1 to 16 characters without spaces, {, } or |");
  if (market || doc.engines !== undefined) {
    const ok = isObject(doc.engines) && isText(doc.engines.fuyu) && isValidRange(doc.engines.fuyu);
    context.check(ok, "engines.fuyu", "must be a version range");
  }
  if (doc.platforms !== undefined) {
    const list = doc.platforms;
    const ok = Array.isArray(list) && list.length > 0 && list.every((item) => PLATFORMS.includes(item)) && new Set(list).size === list.length;
    context.check(ok, "platforms", `must list some of ${PLATFORMS.join(", ")}`);
  }
  if (doc.keybinding !== undefined) context.check(isText(doc.keybinding) && doc.keybinding.length <= 64, "keybinding", "must be a shortcut like Ctrl+Alt+K");
}

function checkSteps(context, doc, scope) {
  const steps = doc.steps;
  if (!context.check(Array.isArray(steps) && steps.length >= 1 && steps.length <= MAX_STEPS, "steps", `must list 1 to ${MAX_STEPS} steps`)) return;
  steps.forEach((step, i) => {
    const path = `steps[${i}]`;
    const spec = checkStep(context, scope, step, path);
    const id = isObject(step) ? step.id : undefined;
    if (id !== undefined && context.check(typeof id === "string" && NAME.test(id), `${path}.id`, "must be a letter then letters, digits, _ or -, at most 32")) {
      if (context.check(!scope.steps.has(id), `${path}.id`, "is used by an earlier step")) scope.steps.set(id, spec ? spec.output : true);
    }
    if (spec?.output) scope.prev = true;
  });
}

export function validateActionDocument(doc, options = {}) {
  const kind = actionKind(doc?.id);
  const context = createContext({ market: kind === "market" });
  if (!context.check(isObject(doc), "", "must be a JSON object")) return { kind, context };
  context.unknown(doc, TOP, "");
  context.check(kind !== null, "id", "must be @<github user>/<name> or local/<8 lowercase letters or digits>");
  if (options.kind !== undefined && kind !== null) context.check(kind === options.kind, "id", `must be a ${options.kind} action id`);
  checkHeader(context, doc, kind);
  if (doc.accepts !== undefined) checkAccepts(context, doc.accepts);
  const input = inputOf(doc);
  const inputKnown = doc.accepts === undefined || (isObject(doc.accepts) && INPUTS.includes(doc.accepts.input));
  const params = new Set();
  if (doc.params !== undefined && context.check(Array.isArray(doc.params) && doc.params.length <= MAX_PARAMS, "params", `must be a list of at most ${MAX_PARAMS}`)) {
    doc.params.forEach((param, i) => checkParam(context, param, `params[${i}]`, params));
  }
  if (doc.surfaces !== undefined) checkSurfaces(context, doc.surfaces, inputKnown ? input : null);
  checkSteps(context, doc, { input: input === "text" || !inputKnown, params, steps: new Map(), prev: false });
  return { kind, context };
}
