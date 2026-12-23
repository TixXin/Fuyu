import { readsLikeHost } from "./hostValue.mjs";

const MAX_LISTED = 32;
const MAX_NAME = 128;

const LOCAL_WORDS = new Set([
  "path", "paths", "pathname", "dir", "dirs", "directory", "directories", "folder", "folders", "cwd", "command", "commands", "cmd", "commandline", "cmdline", "exe", "exec", "executable", "executables",
  "program", "binary", "binaries", "args", "argv", "arguments", "script", "scripts",
]);
const LOCAL_ENDING = /(?:paths?|dir|folder|exe)$/;
const LOCAL_PATH = /^(?:[A-Za-z]:[\\/]|\\\\|file:\/\/|~\/|\/(?:Users|home|Applications|Volumes|Library|opt|usr|bin|tmp|private|var|etc)\/)/;
const FILE_URL = /^file:\/\//i;
const ADDRESS_WORDS = new Set(["url", "urls", "uri", "uris", "endpoint", "endpoints", "host", "hosts", "hostname", "server", "servers", "homeserver", "proxy", "port"]);
const ADDRESS_ENDING = /(?:url|uri)$/;
const ADDRESS_VALUE = /^[a-z][a-z0-9+.-]*:\/\//i;
const HOST_WORDS = new Set(["address", "addr", "domain", "origin", "gateway", "relay", "api", "base", "site", "ip", "smtp", "imap", "instance"]);
const NOT_HOST_WORDS = new Set(["timeout", "version", "size", "count", "limit", "interval", "delay", "retry", "retries", "currency", "language", "locale", "color", "font", "format", "width", "height", "rate"]);
const HOST_VALUE = /^(?:localhost|\[[0-9a-f:]+\]|[a-z0-9-]+(?:\.[a-z0-9-]+)+)(?::\d+)?(?:\/\S*)?$/i;
export const SECRET_WORDS = ["password", "passwd", "token", "secret", "authcode", "apikey", "credential", "cookie", "authorization", "bearer", "webhook", "privatekey", "accesskey"];
export const LEGACY_SECRET_WORDS = SECRET_WORDS.slice(0, 7);

export function isPlainObject(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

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

export function holdsLocal(value) {
  if (typeof value === "string") return LOCAL_PATH.test(value) || FILE_URL.test(value);
  if (!Array.isArray(value)) return false;
  return value.some((item) => holdsLocal(item) || (isPlainObject(item) && objectHasLocal(item)));
}

export function isLocal(key, value) {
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

function namesHostKey(key) {
  const words = keyWords(key);
  return words.some((word) => HOST_WORDS.has(word)) && !NOT_HOST_WORDS.has(words.at(-1));
}

function isAddress(name, text, besideKey) {
  if (namesAddress(name) || ADDRESS_VALUE.test(text)) return true;
  if (namesHostKey(name)) return besideKey || HOST_VALUE.test(text);
  return besideKey && readsLikeHost(text);
}

export function openEntries(config, { labelOf = (_item, index) => index, besideKey = false } = {}) {
  const found = [];
  const walk = (value, name, key, at) => {
    if (Array.isArray(value)) {
      for (const [index, item] of value.entries()) walk(item, name, key, `${at}[${labelOf(item, index, value, name, key)}]`);
    } else if (isPlainObject(value)) {
      for (const [inner, next] of Object.entries(value).filter(([field]) => !looksSecret(field))) {
        if (besideKey && key !== "" && readsLikeHost(inner)) found.push({ key, at: `${at}.${inner}:`, value: inner, address: true });
        walk(next, inner, key === "" ? inner : `${key}.${inner}`, `${at}.${inner}`);
      }
    } else if (typeof value === "string" || typeof value === "number") {
      const text = String(value);
      if (text !== "") found.push({ key, at, value: text, address: isAddress(name, text, besideKey && (typeof value === "string" || namesHostKey(name))) });
    }
  };
  walk(config, "", "", "");
  return found;
}

export function addressEntries(config, besideKey = false) {
  return openEntries(config, { besideKey }).filter((entry) => entry.address);
}

export function addressesOf(config) {
  return addressEntries(config).map(({ key, value }) => ({ key, value }));
}
