const MAX_LISTED = 32;
const MAX_NAME = 128;

const LOCAL_WORDS = new Set([
  "path", "paths", "pathname", "dir", "dirs", "directory", "directories", "folder", "folders", "cwd", "command", "commands", "cmd", "commandline", "cmdline", "exe", "exec", "executable", "executables",
  "program", "binary", "binaries", "args", "argv", "arguments", "script", "scripts",
]);
const LOCAL_ENDING = /(?:paths?|dir|folder|exe)$/;
const LOCAL_PATH = /^(?:[A-Za-z]:[\\/]|\\\\|file:\/\/|~\/|\/(?:Users|home|Applications|Volumes|Library|opt|usr|bin|tmp|private|var|etc)\/)/;
const FILE_URL = /^file:\/\//i;
const ADDRESS_WORDS = new Set(["url", "urls", "uri", "uris", "endpoint", "endpoints", "host", "hosts", "hostname", "server", "servers", "proxy", "port"]);
const ADDRESS_ENDING = /(?:url|uri)$/;
const ADDRESS_VALUE = /^[a-z][a-z0-9+.-]*:\/\//i;
const HOST_WORDS = new Set(["address", "addr", "domain", "origin", "gateway", "relay", "api", "base", "site"]);
const HOST_VALUE = /^(?:localhost|\[[0-9a-f:]+\]|[a-z0-9-]+(?:\.[a-z0-9-]+)+)(?::\d+)?(?:\/\S*)?$/i;
export const SECRET_WORDS = ["password", "passwd", "token", "secret", "authcode", "apikey", "credential", "cookie", "authorization", "bearer", "webhook", "privatekey", "accesskey"];

function isPlainObject(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

export function looksSecret(field) {
  const plain = field.toLowerCase().replace(/[-_]/g, "");
  return SECRET_WORDS.some((word) => plain.includes(word));
}

export function keyWords(key) {
  return key
    .replace(/([A-Z])(?=[A-Z][a-z])/g, "$1 ")
    .replace(/([^A-Z\s])(?=[A-Z])/g, "$1 ")
    .split(/[^\p{L}\p{N}]+/u)
    .filter((word) => word !== "")
    .map((word) => word.toLowerCase());
}

function namesLocal(key) {
  const words = keyWords(key);
  const last = words.at(-1);
  return words.some((word) => LOCAL_WORDS.has(word) || LOCAL_ENDING.test(word)) || last === "file" || last === "files";
}

function holdsLocal(value) {
  if (typeof value === "string") return LOCAL_PATH.test(value) || FILE_URL.test(value);
  if (!Array.isArray(value)) return false;
  return value.some((item) => holdsLocal(item) || (isPlainObject(item) && Object.entries(item).some(([key, inner]) => isLocal(key, inner))));
}

function isLocal(key, value) {
  return typeof value !== "boolean" && typeof value !== "number" && (namesLocal(key) || holdsLocal(value));
}

export function isBlank(value) {
  if (value === null || value === undefined || value === "") return true;
  return typeof value === "object" && Object.keys(value).length === 0;
}

export function takeLocal(config, declared = []) {
  const local = [];
  const walk = (fields, prefix) => {
    const kept = {};
    for (const [key, value] of Object.entries(fields)) {
      const name = `${prefix}${key}`;
      if (isLocal(key, value) || (prefix === "" && declared.includes(key))) {
        if (!isBlank(value)) local.push(name);
        continue;
      }
      if (!isPlainObject(value)) {
        kept[key] = value;
        continue;
      }
      const inner = walk(value, `${name}.`);
      if (Object.keys(inner).length > 0 || Object.keys(value).length === 0) kept[key] = inner;
    }
    return kept;
  };
  return { kept: walk(config, ""), local };
}

export function listedKeys(...lists) {
  const names = lists.flatMap((list) => (Array.isArray(list) ? list : [])).filter((name) => typeof name === "string" && name !== "" && [...name].length <= MAX_NAME);
  return [...new Set(names)].sort().slice(0, MAX_LISTED);
}

export function declaredLocalKeys(schema) {
  const fields = isPlainObject(schema) && isPlainObject(schema.properties) ? schema.properties : {};
  return Object.entries(fields)
    .filter(([, field]) => isPlainObject(field) && (field.localOnly === true || field.format === "file" || field.format === "folder"))
    .map(([key]) => key)
    .sort();
}

function namesAddress(key) {
  return keyWords(key).some((word) => ADDRESS_WORDS.has(word) || ADDRESS_ENDING.test(word));
}

export function addressesOf(config) {
  const found = [];
  const walk = (value, key, path) => {
    if (Array.isArray(value)) {
      for (const item of value) walk(item, key, path);
    } else if (isPlainObject(value)) {
      for (const [name, inner] of Object.entries(value)) walk(inner, name, path === "" ? name : `${path}.${name}`);
    } else if (typeof value === "string" || typeof value === "number") {
      const text = String(value);
      const looksLike = ADDRESS_VALUE.test(text) || (HOST_VALUE.test(text) && keyWords(key).some((word) => HOST_WORDS.has(word)));
      if (namesAddress(key) || looksLike) found.push({ key: path, value: text });
    }
  };
  walk(config, "", "");
  return found;
}

export function movedAddressKeys(wanted, current) {
  return Object.keys(wanted).filter((key) => {
    const next = addressesOf({ [key]: wanted[key] });
    const here = addressesOf({ [key]: current[key] });
    if (next.length === 0) return here.length > 0 && !same(wanted[key], current[key]);
    return next.some((entry) => !here.some((mine) => same(mine, entry)));
  });
}

function keptHere(wanted, current) {
  if (!isPlainObject(current)) return wanted;
  if (!isPlainObject(wanted)) return takeLocal(current).local.length > 0 ? current : wanted;
  const next = {};
  for (const [key, value] of Object.entries(wanted)) next[key] = !isBlank(current[key]) && isLocal(key, current[key]) ? current[key] : keptHere(value, current[key]);
  for (const [key, value] of Object.entries(current)) {
    if (!Object.hasOwn(next, key) && (looksSecret(key) || isLocal(key, value))) next[key] = value;
  }
  return next;
}

function holdsSecret(value) {
  if (Array.isArray(value)) return value.some(holdsSecret);
  return isPlainObject(value) && Object.entries(value).some(([key, inner]) => (looksSecret(key) && !isBlank(inner)) || holdsSecret(inner));
}

export function planConfig(wanted, { values: current = {}, schema = null, hasSecrets = true } = {}, moveAddresses = false) {
  const declared = declaredLocalKeys(schema);
  const { kept } = takeLocal(wanted, declared);
  const guarded = !moveAddresses && (hasSecrets || holdsSecret(current));
  const held = guarded ? movedAddressKeys(kept, current) : [];
  const values = {};
  for (const [key, value] of Object.entries(kept)) {
    if (held.includes(key) || (!isBlank(current[key]) && isLocal(key, current[key]))) continue;
    values[key] = keptHere(value, current[key]);
  }
  return { values, held };
}
