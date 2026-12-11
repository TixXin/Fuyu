export function isPlainObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

export function isSecretField(prop) {
  return isPlainObject(prop) && prop.type === "string" && prop.format === "secret";
}

export const SECRET_PREFIX = "config.";

export function secretNameOf(key) {
  return `${SECRET_PREFIX}${key}`;
}

export function propertiesOf(schema) {
  return isPlainObject(schema?.properties) ? schema.properties : {};
}

export function secretKeysOf(schema) {
  return Object.entries(propertiesOf(schema))
    .filter(([, prop]) => isSecretField(prop))
    .map(([key]) => key);
}

export function defaultsOf(schema) {
  const defaults = {};
  for (const [key, prop] of Object.entries(propertiesOf(schema))) {
    if (isPlainObject(prop) && prop.default !== undefined && !isSecretField(prop)) defaults[key] = structuredClone(prop.default);
  }
  return defaults;
}

function checkScalar(path, value, prop) {
  switch (prop.type) {
    case "boolean":
      return typeof value === "boolean" ? null : `config "${path}" must be a boolean`;
    case "string":
      return typeof value === "string" ? null : `config "${path}" must be a string`;
    case "number":
      return typeof value === "number" && Number.isFinite(value) ? null : `config "${path}" must be a finite number`;
    case "integer":
      return typeof value === "number" && Number.isInteger(value) ? null : `config "${path}" must be an integer`;
    default:
      return `config "${path}" has unsupported schema type "${String(prop.type)}"`;
  }
}

function checkBounds(path, value, prop) {
  if (Array.isArray(prop.enum) && !prop.enum.includes(value)) return `config "${path}" must be one of ${prop.enum.map((item) => JSON.stringify(item)).join(", ")}`;
  if (typeof prop.minimum === "number" && typeof value === "number" && value < prop.minimum) return `config "${path}" must be >= ${prop.minimum}`;
  if (typeof prop.maximum === "number" && typeof value === "number" && value > prop.maximum) return `config "${path}" must be <= ${prop.maximum}`;
  return null;
}

function checkList(path, value, prop, depth) {
  if (depth > 0) return `config "${path}" cannot hold a list inside a list or an object`;
  if (!Array.isArray(value)) return `config "${path}" must be a list`;
  if (typeof prop.minItems === "number" && value.length < prop.minItems) return `config "${path}" needs at least ${prop.minItems} items`;
  if (typeof prop.maxItems === "number" && value.length > prop.maxItems) return `config "${path}" takes at most ${prop.maxItems} items`;
  if (!isPlainObject(prop.items)) return null;
  for (const [index, item] of value.entries()) {
    const problem = checkField(`${path}[${index}]`, item, prop.items, depth + 1);
    if (problem) return problem;
  }
  return null;
}

function checkObject(path, value, prop, depth) {
  if (depth > 1) return `config "${path}" nests objects too deeply`;
  if (!isPlainObject(value)) return `config "${path}" must be an object`;
  const props = propertiesOf(prop);
  for (const [key, item] of Object.entries(value)) {
    if (!Object.hasOwn(props, key)) return `unknown config key "${path}.${key}"`;
    const problem = checkField(`${path}.${key}`, item, props[key], 2);
    if (problem) return problem;
  }
  return null;
}

export function checkField(path, value, prop, depth = 0) {
  if (!isPlainObject(prop)) return `unknown config key "${path}"`;
  if (depth > 0 && isSecretField(prop)) return `config "${path}" can only be a secret at the top level`;
  if (prop.type === "array") return checkList(path, value, prop, depth);
  if (prop.type === "object") return checkObject(path, value, prop, depth);
  return checkScalar(path, value, prop) ?? checkBounds(path, value, prop);
}

export function checkPropertyValue(key, value, prop) {
  if (isSecretField(prop)) return `config "${key}" is a secret: Fuyu keeps it in the credential store, not in config.json`;
  return checkField(key, value, prop);
}
