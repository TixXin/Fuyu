import { ownsService, SERVICE_NAME, serviceScope } from "./names.mjs";

export const MAX_EXTENSION_POINTS = 16;
export const MAX_CONTRIBUTE_POINTS = 32;
export const MAX_CONTRIBUTIONS_PER_POINT = 32;
export const MAX_CONTRIBUTES_BYTES = 64 * 1024;
export const MAX_EXTENSION_SCHEMA_DEPTH = 6;
export const MAX_EXTENSION_SCHEMA_BYTES = 16 * 1024;
export const MAX_EXTENSION_SCHEMA_PROPERTIES = 64;
export const MAX_EXTENSION_SCHEMA_ENUM = 128;
export const MAX_CONTRIBUTES_DEPTH = 12;
export const CONTRIBUTION_ID = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$/;
export const EXTENSION_SCHEMA_TYPES = Object.freeze(["object", "array", "string", "number", "integer", "boolean", "null"]);
export const EXTENSION_SCHEMA_FIELDS = Object.freeze([
  "type",
  "properties",
  "required",
  "items",
  "enum",
  "const",
  "minLength",
  "maxLength",
  "minimum",
  "maximum",
  "minItems",
  "maxItems",
  "additionalProperties",
  "description",
]);

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const isNonNegInt = (value) => Number.isInteger(value) && value >= 0;
const isFiniteNumber = (value) => typeof value === "number" && Number.isFinite(value);

export function isJsonValue(value, depth = 0, maxDepth = MAX_CONTRIBUTES_DEPTH) {
  if (depth > maxDepth) return false;
  if (value === null || typeof value === "boolean" || typeof value === "string") return true;
  if (typeof value === "number") return Number.isFinite(value);
  if (Array.isArray(value)) return value.every((item) => isJsonValue(item, depth + 1, maxDepth));
  if (isObject(value)) return Object.values(value).every((item) => isJsonValue(item, depth + 1, maxDepth));
  return false;
}

function jsonBytes(value) {
  try {
    return Buffer.byteLength(JSON.stringify(value), "utf8");
  } catch {
    return Infinity;
  }
}

function cloneJson(value) {
  return value === undefined ? undefined : JSON.parse(JSON.stringify(value));
}

function jsonEqual(a, b) {
  if (a === b) return true;
  if (a === null || b === null || typeof a !== typeof b) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    return a.every((item, index) => jsonEqual(item, b[index]));
  }
  if (typeof a === "object") {
    const aKeys = Object.keys(a);
    const bKeys = Object.keys(b);
    if (aKeys.length !== bKeys.length) return false;
    return aKeys.every((key) => Object.hasOwn(b, key) && jsonEqual(a[key], b[key]));
  }
  return false;
}

function matchesType(value, expected) {
  if (expected === "null") return value === null;
  if (expected === "array") return Array.isArray(value);
  if (expected === "object") return isObject(value);
  if (expected === "integer") return Number.isInteger(value);
  if (expected === "number") return isFiniteNumber(value);
  return typeof value === expected;
}

function checkSchemaNode(node, path, report, depth) {
  if (!isObject(node)) return report(path, `${path} must be a JSON Schema object`);
  if (depth > MAX_EXTENSION_SCHEMA_DEPTH) return report(path, `${path} exceeds maximum schema depth of ${MAX_EXTENSION_SCHEMA_DEPTH}`);
  for (const key of Object.keys(node)) {
    if (!EXTENSION_SCHEMA_FIELDS.includes(key)) report(`${path}.${key}`, `${path}.${key} is not a supported schema keyword`);
  }
  if (node.description !== undefined && typeof node.description !== "string") report(`${path}.description`, `${path}.description must be text`);
  if (node.type !== undefined) {
    const types = Array.isArray(node.type) ? node.type : [node.type];
    if (types.length === 0 || !types.every((item) => typeof item === "string" && EXTENSION_SCHEMA_TYPES.includes(item))) {
      report(`${path}.type`, `${path}.type must be one of ${EXTENSION_SCHEMA_TYPES.join(", ")}`);
    }
  }
  if (node.const !== undefined && !isJsonValue(node.const, 0, MAX_EXTENSION_SCHEMA_DEPTH)) {
    report(`${path}.const`, `${path}.const must be a JSON value`);
  }
  if (node.enum !== undefined) {
    if (!Array.isArray(node.enum) || node.enum.length === 0 || node.enum.length > MAX_EXTENSION_SCHEMA_ENUM || !node.enum.every((item) => isJsonValue(item, 0, MAX_EXTENSION_SCHEMA_DEPTH))) {
      report(`${path}.enum`, `${path}.enum must be a non-empty list of at most ${MAX_EXTENSION_SCHEMA_ENUM} JSON values`);
    }
  }
  if (node.minLength !== undefined && !isNonNegInt(node.minLength)) report(`${path}.minLength`, `${path}.minLength must be a non-negative integer`);
  if (node.maxLength !== undefined && !isNonNegInt(node.maxLength)) report(`${path}.maxLength`, `${path}.maxLength must be a non-negative integer`);
  if (isNonNegInt(node.minLength) && isNonNegInt(node.maxLength) && node.minLength > node.maxLength) {
    report(`${path}.minLength`, `${path}.minLength must not exceed maxLength`);
  }
  if (node.minimum !== undefined && !isFiniteNumber(node.minimum)) report(`${path}.minimum`, `${path}.minimum must be a finite number`);
  if (node.maximum !== undefined && !isFiniteNumber(node.maximum)) report(`${path}.maximum`, `${path}.maximum must be a finite number`);
  if (isFiniteNumber(node.minimum) && isFiniteNumber(node.maximum) && node.minimum > node.maximum) {
    report(`${path}.minimum`, `${path}.minimum must not exceed maximum`);
  }
  if (node.minItems !== undefined && !isNonNegInt(node.minItems)) report(`${path}.minItems`, `${path}.minItems must be a non-negative integer`);
  if (node.maxItems !== undefined && !isNonNegInt(node.maxItems)) report(`${path}.maxItems`, `${path}.maxItems must be a non-negative integer`);
  if (isNonNegInt(node.minItems) && isNonNegInt(node.maxItems) && node.minItems > node.maxItems) {
    report(`${path}.minItems`, `${path}.minItems must not exceed maxItems`);
  }
  if (node.required !== undefined) {
    if (!Array.isArray(node.required) || node.required.length > MAX_EXTENSION_SCHEMA_PROPERTIES || !node.required.every((item) => typeof item === "string" && item.trim() !== "")) {
      report(`${path}.required`, `${path}.required must be a list of up to ${MAX_EXTENSION_SCHEMA_PROPERTIES} property names`);
    }
  }
  if (node.properties !== undefined) {
    if (!isObject(node.properties)) report(`${path}.properties`, `${path}.properties must be an object`);
    else {
      const entries = Object.entries(node.properties);
      if (entries.length > MAX_EXTENSION_SCHEMA_PROPERTIES) report(`${path}.properties`, `${path}.properties allows at most ${MAX_EXTENSION_SCHEMA_PROPERTIES} properties`);
      for (const [prop, sub] of entries) checkSchemaNode(sub, `${path}.properties.${prop}`, report, depth + 1);
    }
  }
  if (node.items !== undefined) checkSchemaNode(node.items, `${path}.items`, report, depth + 1);
  if (node.additionalProperties !== undefined && typeof node.additionalProperties !== "boolean") {
    checkSchemaNode(node.additionalProperties, `${path}.additionalProperties`, report, depth + 1);
  }
}

export function checkExtensionSchema(schema, path, check, code = "extension-point-schema") {
  const report = (at, message) => check.error(at, code, message);
  if (!isObject(schema)) return report(path, `${path} must be a JSON Schema object`);
  if (jsonBytes(schema) > MAX_EXTENSION_SCHEMA_BYTES) return report(path, `${path} exceeds maximum size of ${MAX_EXTENSION_SCHEMA_BYTES} bytes`);
  checkSchemaNode(schema, path, report, 0);
}

export function validateExtensionSchema(schema, path = "schema") {
  const errors = [];
  checkExtensionSchema(schema, path, { error: (at, code, message) => errors.push({ path: at, code, message }) });
  return { ok: errors.length === 0, errors };
}

function validateNode(schema, value, path, errors, depth) {
  if (!isObject(schema)) return;
  if (depth > MAX_EXTENSION_SCHEMA_DEPTH + 2) {
    errors.push({ path, message: `${path} exceeds maximum validation depth` });
    return;
  }
  if (schema.type !== undefined) {
    const types = Array.isArray(schema.type) ? schema.type : [schema.type];
    if (!types.some((expected) => matchesType(value, expected))) {
      errors.push({ path, message: `${path} must be of type ${types.join(" | ")}` });
      return;
    }
  }
  if (schema.const !== undefined && !jsonEqual(value, schema.const)) {
    errors.push({ path, message: `${path} must equal ${JSON.stringify(schema.const)}` });
  }
  if (Array.isArray(schema.enum) && !schema.enum.some((item) => jsonEqual(value, item))) {
    errors.push({ path, message: `${path} must be one of ${schema.enum.map((item) => JSON.stringify(item)).join(", ")}` });
  }
  if (typeof value === "string") {
    if (isNonNegInt(schema.minLength) && value.length < schema.minLength) errors.push({ path, message: `${path} must be at least ${schema.minLength} characters` });
    if (isNonNegInt(schema.maxLength) && value.length > schema.maxLength) errors.push({ path, message: `${path} must be at most ${schema.maxLength} characters` });
  }
  if (isFiniteNumber(value)) {
    if (isFiniteNumber(schema.minimum) && value < schema.minimum) errors.push({ path, message: `${path} must be >= ${schema.minimum}` });
    if (isFiniteNumber(schema.maximum) && value > schema.maximum) errors.push({ path, message: `${path} must be <= ${schema.maximum}` });
  }
  if (Array.isArray(value)) {
    if (isNonNegInt(schema.minItems) && value.length < schema.minItems) errors.push({ path, message: `${path} must have at least ${schema.minItems} items` });
    if (isNonNegInt(schema.maxItems) && value.length > schema.maxItems) errors.push({ path, message: `${path} must have at most ${schema.maxItems} items` });
    if (isObject(schema.items)) value.forEach((item, index) => validateNode(schema.items, item, `${path}[${index}]`, errors, depth + 1));
  }
  if (isObject(value)) {
    if (Array.isArray(schema.required)) {
      for (const req of schema.required) {
        if (!Object.hasOwn(value, req) || value[req] === undefined) errors.push({ path: `${path}.${req}`, message: `${path}.${req} is required` });
      }
    }
    const props = isObject(schema.properties) ? schema.properties : null;
    if (props) {
      for (const [key, sub] of Object.entries(props)) {
        if (Object.hasOwn(value, key) && value[key] !== undefined) validateNode(sub, value[key], `${path}.${key}`, errors, depth + 1);
      }
    }
    if (schema.additionalProperties === false) {
      for (const key of Object.keys(value)) {
        if (!props || !Object.hasOwn(props, key)) errors.push({ path: `${path}.${key}`, message: `${path}.${key} is not allowed` });
      }
    } else if (isObject(schema.additionalProperties)) {
      for (const [key, item] of Object.entries(value)) {
        if (!props || !Object.hasOwn(props, key)) validateNode(schema.additionalProperties, item, `${path}.${key}`, errors, depth + 1);
      }
    }
  }
}

export function validateExtensionValue(schema, value, path = "data") {
  const errors = [];
  if (schema !== undefined && schema !== null) validateNode(schema, value, path, errors, 0);
  return { ok: errors.length === 0, errors };
}

export function checkExtensionPoints(app, pluginName, path, check, options = {}) {
  const value = app.extensionPoints;
  if (value === undefined) return;
  if (!isObject(value)) return check.error(path, "type", `${path} must map extension point names to definitions`);
  const entries = Object.entries(value);
  if (entries.length > MAX_EXTENSION_POINTS) {
    check.error(path, "extension-point-limit", `${path}: at most ${MAX_EXTENSION_POINTS} extension points per plugin`);
  }
  const replaces = Array.isArray(app.replaces) ? app.replaces : [];
  const scope = serviceScope(pluginName);
  for (const [pointName, spec] of entries) {
    const at = `${path}.${pointName}`;
    if (!SERVICE_NAME.test(pointName)) {
      check.error(at, "extension-point-name", `${at}: "${pointName}" must match <name>/v<version> (e.g. "${scope ? `${scope}.sinks/v1` : "scope.point/v1"}")`);
    } else if (!options.builtin && !replaces.includes(pointName) && !ownsService(pluginName, pointName)) {
      const hint = scope ? `name it ${scope}.<point>/v1` : "only a plugin named @scope/name, with a scope of lowercase letters, digits and dashes, can declare extension points";
      check.error(at, "extension-point-scope", `${at}: "${pointName}" is not under this plugin's scope; ${hint}`);
    }
    if (!isObject(spec)) {
      check.error(at, "type", `${at} must be an object`);
      continue;
    }
    if (spec.description !== undefined && typeof spec.description !== "string") {
      check.localized(spec.description, `${at}.description`, false);
    } else if (typeof spec.description === "string" && spec.description.trim() === "") {
      check.error(`${at}.description`, "type", `${at}.description must not be empty`);
    }
    if (spec.multiple !== undefined && typeof spec.multiple !== "boolean") {
      check.error(`${at}.multiple`, "type", `${at}.multiple must be true or false`);
    }
    if (spec.schema !== undefined) checkExtensionSchema(spec.schema, `${at}.schema`, check);
    check.unknown(spec, ["description", "schema", "multiple"], `${at}.`);
  }
}

export function checkContributes(app, path, check) {
  const value = app.contributes;
  if (value === undefined) return;
  if (!isObject(value)) return check.error(path, "type", `${path} must map extension point names to non-empty JSON arrays`);
  if (jsonBytes(value) > MAX_CONTRIBUTES_BYTES) {
    check.error(path, "contributes-entry", `${path} exceeds maximum total size of ${MAX_CONTRIBUTES_BYTES} bytes`);
  }
  const entries = Object.entries(value);
  if (entries.length > MAX_CONTRIBUTE_POINTS) {
    check.error(path, "contributes-entry", `${path}: at most ${MAX_CONTRIBUTE_POINTS} target extension points per plugin`);
  }
  for (const [pointName, items] of entries) {
    const at = `${path}.${pointName}`;
    if (!SERVICE_NAME.test(pointName)) {
      check.error(at, "contributes-point", `${at}: "${pointName}" is not a valid extension point name (expected <name>/v<version>)`);
    }
    if (!Array.isArray(items) || items.length === 0 || items.length > MAX_CONTRIBUTIONS_PER_POINT) {
      check.error(at, "contributes-entry", `${at} must be a non-empty list of 1-${MAX_CONTRIBUTIONS_PER_POINT} JSON entries`);
      continue;
    }
    items.forEach((item, index) => {
      if (!isJsonValue(item, 0, MAX_CONTRIBUTES_DEPTH)) {
        check.error(`${at}[${index}]`, "contributes-entry", `${at}[${index}] must be a valid JSON value within depth ${MAX_CONTRIBUTES_DEPTH}`);
      }
    });
  }
}

export function extensionPointsOf(app) {
  if (!isObject(app) || !isObject(app.extensionPoints)) return {};
  const result = {};
  for (const [pointName, spec] of Object.entries(app.extensionPoints)) {
    if (!SERVICE_NAME.test(pointName) || !isObject(spec)) continue;
    result[pointName] = {
      ...(spec.description !== undefined ? { description: typeof spec.description === "string" ? spec.description : { ...spec.description } } : {}),
      ...(spec.schema !== undefined ? { schema: cloneJson(spec.schema) } : {}),
      multiple: spec.multiple !== false,
    };
  }
  return result;
}

export function contributesOf(app) {
  if (!isObject(app) || !isObject(app.contributes)) return {};
  const result = {};
  for (const [pointName, items] of Object.entries(app.contributes)) {
    if (!SERVICE_NAME.test(pointName) || !Array.isArray(items) || items.length === 0) continue;
    result[pointName] = items.filter((item) => isJsonValue(item, 0, MAX_CONTRIBUTES_DEPTH)).map(cloneJson);
  }
  return result;
}
