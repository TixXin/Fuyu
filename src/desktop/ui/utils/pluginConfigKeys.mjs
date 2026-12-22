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
export const LEGACY_SECRET_WORDS = SECRET_WORDS.slice(0, 7);
const IDENTITY_KEYS = ["id", "name", "key", "label", "title", "account", "user", "username", "alias"];

function isPlainObject(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

export function looksSecret(field, words = SECRET_WORDS) {
  const plain = field.toLowerCase().replace(/[-_]/g, "");
  return words.some((word) => plain.includes(word));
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

function objectHasLocal(fields) {
  return Object.entries(fields).some(([key, inner]) => isLocal(key, inner) || (isPlainObject(inner) && objectHasLocal(inner)));
}

function holdsLocal(value) {
  if (typeof value === "string") return LOCAL_PATH.test(value) || FILE_URL.test(value);
  if (!Array.isArray(value)) return false;
  return value.some((item) => holdsLocal(item) || (isPlainObject(item) && objectHasLocal(item)));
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
    const next = addressesOf({ [key]: wanted[key] }).filter((entry) => entry.value !== "");
    const here = addressesOf({ [key]: current[key] }).filter((entry) => entry.value !== "");
    return (
      next.some((entry) => !here.some((mine) => same(mine, entry))) ||
      here.some((mine) => !next.some((entry) => entry.key === mine.key))
    );
  });
}

function holdsSecret(value) {
  if (Array.isArray(value)) return value.some(holdsSecret);
  return isPlainObject(value) && Object.entries(value).some(([key, inner]) => (looksSecret(key) && !isBlank(inner)) || holdsSecret(inner));
}

function hasKeepable(value) {
  return holdsSecret(value) || holdsLocal(value) || (isPlainObject(value) && takeLocal(value).local.length > 0);
}

function onlyKept(value) {
  if (Array.isArray(value)) return holdsSecret(value) || holdsLocal(value) ? value : undefined;
  if (!isPlainObject(value)) return undefined;
  const kept = {};
  for (const [key, inner] of Object.entries(value)) {
    if (!isBlank(inner) && (looksSecret(key) || isLocal(key, inner))) {
      kept[key] = inner;
    } else {
      const nested = onlyKept(inner);
      if (nested !== undefined) kept[key] = nested;
    }
  }
  return Object.keys(kept).length > 0 ? kept : undefined;
}

function sameEntry(wanted, current) {
  if (Array.isArray(current)) return !holdsSecret(current) || (Array.isArray(wanted) && canMergeArray(wanted, current));
  if (!isPlainObject(current) || !holdsSecret(current)) return true;
  if (!isPlainObject(wanted)) return false;
  return !IDENTITY_KEYS.some((id) => !isBlank(wanted[id]) && !isBlank(current[id]) && wanted[id] !== current[id]);
}

function canMergeArray(wanted, current) {
  return wanted.length >= current.length && current.every((item, at) => sameEntry(wanted[at], item));
}

function keptHere(wanted, current) {
  if (Array.isArray(current)) {
    if (holdsLocal(current)) return current;
    if (!holdsSecret(current)) return wanted;
    if (!Array.isArray(wanted) || !canMergeArray(wanted, current)) return current;
    return wanted.map((item, at) => (at < current.length ? keptHere(item, current[at]) : item));
  }
  if (!isPlainObject(current)) return wanted;
  if (!isPlainObject(wanted)) return hasKeepable(current) ? current : wanted;
  const next = {};
  for (const [key, value] of Object.entries(wanted)) {
    if (looksSecret(key)) {
      if (!isBlank(current[key])) next[key] = current[key];
      continue;
    }
    next[key] = !isBlank(current[key]) && isLocal(key, current[key]) ? current[key] : keptHere(value, current[key]);
  }
  for (const [key, value] of Object.entries(current)) {
    if (Object.hasOwn(next, key)) continue;
    if (!isBlank(value) && (looksSecret(key) || isLocal(key, value))) {
      next[key] = value;
    } else {
      const nested = onlyKept(value);
      if (nested !== undefined) next[key] = nested;
    }
  }
  return next;
}

export function planConfig(wanted, { values: current = {}, schema = null, localKeys = null, hasSecrets = true } = {}, moveAddresses = false) {
  const declared = Array.isArray(localKeys) ? localKeys : declaredLocalKeys(schema);
  const { kept } = takeLocal(wanted, declared);
  const guarded = !moveAddresses && (hasSecrets || holdsSecret(current));
  const held = guarded ? movedAddressKeys(kept, current) : [];
  const values = {};
  for (const [key, value] of Object.entries(kept)) {
    if (looksSecret(key) || held.includes(key) || (!isBlank(current[key]) && isLocal(key, current[key]))) continue;
    values[key] = keptHere(value, current[key]);
  }
  return { values, held };
}
