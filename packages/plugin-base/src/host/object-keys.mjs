import { serviceError } from "./services.mjs";

export const UNSAFE_KEYS = Object.freeze(["__proto__", "constructor", "prototype"]);
const UNSAFE = new Set(UNSAFE_KEYS);

export function isUnsafeKey(key) {
  return typeof key === "string" && UNSAFE.has(key);
}

export function assertSafeKey(key, what) {
  if (isUnsafeKey(key)) throw serviceError("bad-params", `${what} cannot be ${JSON.stringify(key)}`);
  return key;
}

export function setOwn(target, key, value) {
  Object.defineProperty(target, key, { value, writable: true, enumerable: true, configurable: true });
  return target;
}
