import { createContext, runInContext } from "node:vm";

export const REGEX_TIMEOUT_MS = 50;
const REGEX_ATTEMPTS = 3;
export const TRANSFORM_REGEX_TIMEOUT_MS = 1000;

const PATTERNS = {
  url: /^(?:https?:\/\/|www\.)[^\s]+$/i,
  email: /^[^\s@]+@[^\s@]+\.[^\s@]+$/,
  number: /^[-+]?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?(?:e[-+]?\d+)?$/i,
  path: /^(?:[A-Za-z]:[\\/]|\\\\[^\\\s]|\/|~[\\/])[^\r\n]*$/,
  timestamp: /^\d{10}(?:\d{3})?$/,
};

let sandbox = null;

export function inSandbox(code, values, timeoutMs) {
  sandbox ??= createContext(Object.create(null));
  for (const [key, value] of Object.entries(values)) sandbox[key] = value;
  try {
    return runInContext(code, sandbox, { timeout: timeoutMs });
  } finally {
    for (const key of Object.keys(values)) delete sandbox[key];
  }
}

function cpuMs() {
  const { user, system } = process.threadCpuUsage?.() ?? process.cpuUsage();
  return (user + system) / 1000;
}

export function regexTest(pattern, text, timeoutMs = REGEX_TIMEOUT_MS, { run = inSandbox, cpu = cpuMs } = {}) {
  const started = cpu();
  const limits = [...Array(REGEX_ATTEMPTS).fill(timeoutMs), Math.max(timeoutMs, TRANSFORM_REGEX_TIMEOUT_MS)];
  for (const limit of limits) {
    try {
      return run("new RegExp(p).test(t)", { p: pattern, t: text }, limit) === true;
    } catch (error) {
      if (error?.code !== "ERR_SCRIPT_EXECUTION_TIMEOUT" || cpu() - started >= timeoutMs / 2) return false;
    }
  }
  return false;
}

function isJson(text) {
  try {
    const value = JSON.parse(text);
    return typeof value === "object" && value !== null;
  } catch {
    return false;
  }
}

export function matchesKind(kind, text) {
  const trimmed = text.trim();
  if (kind === "json") return isJson(trimmed);
  if (kind === "path") return PATTERNS.path.test(trimmed);
  return Object.hasOwn(PATTERNS, kind) && PATTERNS[kind].test(trimmed);
}

export function inputMatches(accepts, text, timeoutMs = REGEX_TIMEOUT_MS) {
  if (accepts?.input !== "text" || typeof text !== "string") return false;
  const length = [...text].length;
  if (length < (accepts.minLength ?? 1) || (accepts.maxLength !== undefined && length > accepts.maxLength)) return false;
  const match = accepts.match;
  if (match === undefined) return true;
  if (typeof match === "string") return matchesKind(match, text);
  return typeof match?.regex === "string" && regexTest(match.regex, text, timeoutMs);
}
