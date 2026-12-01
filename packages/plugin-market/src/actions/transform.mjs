import { checkBoolean, checkInteger, checkRegex, checkTemplate, regexGroups } from "./context.mjs";

export const JSON_PATH = /^[^.\s[\]]+(?:\.[^.\s[\]]+)*$/;
export const MAX_JSON_PATH = 200;

const TIMESTAMP_UNITS = ["auto", "s", "ms"];
const DATE_UNITS = ["s", "ms"];

export function checkJsonPath(context, value, path) {
  return context.check(typeof value === "string" && value.length <= MAX_JSON_PATH && JSON_PATH.test(value), path, "must be a dot path like data.items.0.name");
}

function checkPattern(context, step, path) {
  if (step.ignoreCase !== undefined) checkBoolean(context, step.ignoreCase, `${path}.ignoreCase`);
  return checkRegex(context, step.pattern, `${path}.pattern`);
}

const OPS = {
  trim: [],
  upper: [],
  lower: [],
  "url-encode": [],
  "url-decode": [],
  "base64-encode": [],
  "base64-decode": [],
  "json-format": [],
  template: [],
  replace: [
    ["pattern", "replacement", "ignoreCase"],
    (context, scope, step, path) => {
      checkPattern(context, step, path);
      checkTemplate(context, scope, step.replacement, `${path}.replacement`);
    },
  ],
  extract: [
    ["pattern", "group", "ignoreCase"],
    (context, scope, step, path) => {
      if (!checkPattern(context, step, path) || step.group === undefined) return;
      const groups = regexGroups(step.pattern);
      checkInteger(context, step.group, `${path}.group`, 0, groups);
    },
  ],
  "json-get": [["path"], (context, scope, step, path) => checkJsonPath(context, step.path, `${path}.path`)],
  "timestamp-to-date": [
    ["unit"],
    (context, scope, step, path) => {
      if (step.unit !== undefined) context.check(TIMESTAMP_UNITS.includes(step.unit), `${path}.unit`, `must be one of ${TIMESTAMP_UNITS.join(", ")}`);
    },
  ],
  "date-to-timestamp": [
    ["unit"],
    (context, scope, step, path) => {
      if (step.unit !== undefined) context.check(DATE_UNITS.includes(step.unit), `${path}.unit`, `must be one of ${DATE_UNITS.join(", ")}`);
    },
  ],
};

export const TRANSFORM_OPS = Object.freeze(Object.keys(OPS));

export function checkTransform(context, scope, step, path) {
  checkTemplate(context, scope, step.text, `${path}.text`);
  if (!context.check(Object.hasOwn(OPS, step.op), `${path}.op`, `must be one of ${TRANSFORM_OPS.join(", ")}`)) return ["op", "text"];
  const [fields = [], check] = OPS[step.op];
  check?.(context, scope, step, path);
  return ["op", "text", ...fields];
}
