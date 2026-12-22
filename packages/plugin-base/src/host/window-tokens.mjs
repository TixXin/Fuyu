import { randomBytes, timingSafeEqual } from "node:crypto";

export function sameToken(given, token) {
  if (typeof given !== "string" || given.length !== token.length) return false;
  return timingSafeEqual(Buffer.from(given), Buffer.from(token));
}

const named = (value) => typeof value === "string" && value !== "";

export class WindowTokens {
  constructor() {
    this.bound = new Map();
    this.keys = new Map();
  }

  issue({ window, windowId, owner, plugin = owner, shell = false }) {
    const complete = [window, windowId, owner].every(named) && (named(plugin) || (plugin === null && shell));
    if (!complete) throw new TypeError("a window token needs { window, windowId, owner }");
    const group = JSON.stringify([window, owner, windowId]);
    const key = JSON.stringify([group, plugin, shell]);
    const existing = this.keys.get(key);
    if (existing) return existing;
    const token = randomBytes(32).toString("hex");
    this.keys.set(key, token);
    this.bound.set(token, Object.freeze({ window, windowId, owner, plugin, shell, group, key }));
    return token;
  }

  resolve(given) {
    if (typeof given !== "string") return null;
    for (const [token, binding] of this.bound) if (sameToken(given, token)) return binding;
    return null;
  }

  shellGroups(matches) {
    return new Set([...this.bound.values()].filter(({ shell, plugin }) => shell && plugin !== null && matches(plugin)).map(({ group }) => group));
  }

  revoke(matches) {
    let revoked = 0;
    for (const [token, binding] of [...this.bound]) {
      if (!matches(binding)) continue;
      this.bound.delete(token);
      this.keys.delete(binding.key);
      revoked += 1;
    }
    return revoked;
  }
}
