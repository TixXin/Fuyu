import dns from "node:dns";
import { isIP } from "node:net";

export const VALID_NETWORK_RULE = /^(?:\*\.)?(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z][a-z0-9-]{0,62}$|^localhost$/;
export const MAX_REDIRECTS = 10;

export function compileNetworkPolicy(rawRules) {
  if (rawRules === undefined) {
    return { valid: true, allowLocalhost: false, exact: new Set(), wildcards: [] };
  }
  if (!Array.isArray(rawRules)) {
    return { valid: false, reason: "invalid-network-policy", allowLocalhost: false, exact: new Set(), wildcards: [] };
  }
  let allowLocalhost = false;
  const exact = new Set();
  const wildcards = [];
  for (const item of rawRules) {
    if (typeof item !== "string" || item.length === 0 || item.length > 253 || !VALID_NETWORK_RULE.test(item)) {
      return { valid: false, reason: "invalid-network-policy", allowLocalhost: false, exact: new Set(), wildcards: [] };
    }
    if (item === "localhost") {
      allowLocalhost = true;
    } else if (item.startsWith("*.")) {
      const suffix = item.slice(1);
      if (!wildcards.includes(suffix)) wildcards.push(suffix);
    } else {
      exact.add(item);
    }
  }
  return { valid: true, allowLocalhost, exact, wildcards };
}

export function declaresHost(hostname, declaredList) {
  const policy = compileNetworkPolicy(declaredList);
  if (!policy.valid || typeof hostname !== "string" || !hostname) return false;
  const host = hostname.toLowerCase();
  if (host.endsWith(".")) return false;
  if ((host === "localhost" || host === "127.0.0.1") && policy.allowLocalhost) return true;
  if (host.startsWith("[") || host.endsWith("]") || isIP(host) !== 0) return false;
  return policy.exact.has(host) || policy.wildcards.some((suffix) => host.endsWith(suffix) && host !== suffix.slice(1));
}

function parseRawAuthority(rawUrl) {
  if (typeof rawUrl !== "string") return null;
  const trimmed = rawUrl.trim();
  const schemeMatch = /^([a-zA-Z][a-zA-Z0-9+.-]*):\/\//.exec(trimmed);
  if (!schemeMatch) return null;
  const rest = trimmed.slice(schemeMatch[0].length);
  let end = rest.length;
  for (let i = 0; i < rest.length; i += 1) {
    const ch = rest[i];
    if (ch === "/" || ch === "?" || ch === "#") {
      end = i;
      break;
    }
  }
  const authority = rest.slice(0, end);
  if (!authority) return null;
  if (authority.includes("@")) return { hasCredentials: true, rawHost: "", rawPort: null };
  if (authority.startsWith("[")) {
    const closeIdx = authority.indexOf("]");
    if (closeIdx === -1) return null;
    const rawHost = authority.slice(0, closeIdx + 1);
    const tail = authority.slice(closeIdx + 1);
    if (!tail) return { hasCredentials: false, rawHost, rawPort: null };
    if (!tail.startsWith(":")) return null;
    return { hasCredentials: false, rawHost, rawPort: tail.slice(1) };
  }
  const colonIdx = authority.indexOf(":");
  if (colonIdx === -1) return { hasCredentials: false, rawHost: authority, rawPort: null };
  if (authority.indexOf(":", colonIdx + 1) !== -1) return null;
  return {
    hasCredentials: false,
    rawHost: authority.slice(0, colonIdx),
    rawPort: authority.slice(colonIdx + 1),
  };
}

function isObfuscatedNumericHost(rawHost) {
  const lower = rawHost.toLowerCase();
  if (/^\d+$/.test(lower)) return true;
  if (/^0x[0-9a-f]+$/.test(lower)) return true;
  const parts = lower.split(".");
  if (parts.every((part) => /^(?:0x[0-9a-f]+|\d+)$/.test(part))) {
    if (parts.length !== 4) return true;
    for (const part of parts) {
      if (part.startsWith("0x")) return true;
      if (part.length > 1 && part.startsWith("0")) return true;
      const n = Number(part);
      if (!Number.isInteger(n) || n < 0 || n > 255) return true;
    }
  }
  return false;
}

export function undeclaredNetworkError(plugin, host, reason = "undeclared-host", extra = {}) {
  const id = plugin || "unknown";
  const target = host || "unknown";
  return Object.assign(new Error(`plugin ${id} fetched undeclared host ${target}`), {
    code: "undeclared-network",
    host: target,
    reason,
    ...extra,
  });
}

export function networkGatewayError(message, code = "network-gateway-unavailable") {
  return Object.assign(new Error(message), { code });
}

export function evaluateNetworkTarget(rawInput, policy, { blockedLocalPorts = [], previousWasExternal = false } = {}) {
  const rawString = typeof rawInput === "string" || rawInput instanceof URL ? String(rawInput) : typeof rawInput?.url === "string" ? rawInput.url : "";
  if (!rawString) return { ok: false, reason: "invalid-url", host: "" };

  const rawAuth = parseRawAuthority(rawString);
  let url;
  try {
    url = new URL(rawString);
  } catch {
    return { ok: false, reason: "invalid-url", host: "" };
  }
  const hostname = url.hostname.toLowerCase();
  if (!policy || policy.valid !== true) {
    return { ok: false, reason: "invalid-network-policy", host: hostname };
  }
  if (!rawAuth) {
    return { ok: false, reason: "invalid-url", host: hostname };
  }
  if (rawAuth.hasCredentials || url.username !== "" || url.password !== "") {
    return { ok: false, reason: "credentials-denied", host: hostname };
  }
  if (!hostname || hostname.endsWith(".") || rawAuth.rawHost.endsWith(".")) {
    return { ok: false, reason: "trailing-dot-denied", host: hostname };
  }
  if (isObfuscatedNumericHost(rawAuth.rawHost)) {
    return { ok: false, reason: "ip-direct-denied", host: hostname };
  }

  const rawHostLower = rawAuth.rawHost.toLowerCase();
  const bareHost = hostname.replace(/^\[|\]$/g, "");
  const ipKind = hostname.startsWith("[") || hostname.endsWith("]") ? 6 : isIP(bareHost);
  const isAllowedLoopbackLiteral = ipKind === 4 && bareHost === "127.0.0.1" && rawHostLower === "127.0.0.1";

  if (ipKind !== 0 && !isAllowedLoopbackLiteral) {
    return { ok: false, reason: "ip-direct-denied", host: hostname };
  }

  const isLocal = hostname === "localhost" || isAllowedLoopbackLiteral;
  if (isLocal) {
    if (!policy.allowLocalhost) {
      return { ok: false, reason: "undeclared-host", host: hostname };
    }
    if (previousWasExternal) {
      return { ok: false, reason: "external-to-local-redirect-denied", host: hostname };
    }
    if (url.protocol !== "http:" && url.protocol !== "https:") {
      return { ok: false, reason: "protocol-denied", host: hostname };
    }
    if (rawAuth.rawPort !== null && !/^[1-9]\d{0,4}$/.test(rawAuth.rawPort)) {
      return { ok: false, reason: "port-denied", host: hostname };
    }
    const port = rawAuth.rawPort !== null ? Number(rawAuth.rawPort) : url.protocol === "https:" ? 443 : 80;
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      return { ok: false, reason: "port-denied", host: hostname };
    }
    for (const blocked of blockedLocalPorts) {
      if (Number(blocked) === port) {
        return { ok: false, reason: "internal-port-denied", host: hostname, port };
      }
    }
    return { ok: true, url, hostname, port, isLocal: true };
  }

  const matchesDomain =
    policy.exact.has(hostname) ||
    policy.wildcards.some((suffix) => hostname.endsWith(suffix) && hostname !== suffix.slice(1));
  if (!matchesDomain) {
    return { ok: false, reason: "undeclared-host", host: hostname };
  }
  if (url.protocol !== "https:") {
    return { ok: false, reason: "protocol-denied", host: hostname };
  }
  if (rawAuth.rawPort !== null && rawAuth.rawPort !== "443") {
    return { ok: false, reason: "port-denied", host: hostname, port: Number(rawAuth.rawPort) || 0 };
  }
  if (url.port !== "" && url.port !== "443") {
    return { ok: false, reason: "port-denied", host: hostname, port: Number(url.port) || 0 };
  }
  return { ok: true, url, hostname, port: 443, isLocal: false };
}

function parseIpv4Octets(ip) {
  const parts = ip.split(".");
  if (parts.length !== 4) return null;
  const nums = parts.map((p) => (/^(?:0|[1-9]\d{0,2})$/.test(p) ? Number(p) : -1));
  if (nums.some((n) => n < 0 || n > 255)) return null;
  return nums;
}

function isPublicUnicastIpv4Octets([a, b, c, d]) {
  if (a === 0) return false;
  if (a === 10) return false;
  if (a === 100 && b >= 64 && b <= 127) return false;
  if (a === 127) return false;
  if (a === 169 && b === 254) return false;
  if (a === 172 && b >= 16 && b <= 31) return false;
  if (a === 192 && b === 0 && c === 0) return false;
  if (a === 192 && b === 0 && c === 2) return false;
  if (a === 192 && b === 168) return false;
  if (a === 198 && (b === 18 || b === 19)) return false;
  if (a === 198 && b === 51 && c === 100) return false;
  if (a === 203 && b === 0 && c === 113) return false;
  if (a >= 224) return false;
  if (a === 255 && b === 255 && c === 255 && d === 255) return false;
  return true;
}

function expandIpv6Words(ip) {
  const zoneIdx = ip.indexOf("%");
  const clean = (zoneIdx === -1 ? ip : ip.slice(0, zoneIdx)).toLowerCase();
  let working = clean;
  const lastColon = working.lastIndexOf(":");
  if (lastColon !== -1 && working.slice(lastColon + 1).includes(".")) {
    const octets = parseIpv4Octets(working.slice(lastColon + 1));
    if (!octets) return null;
    const hi = ((octets[0] << 8) | octets[1]).toString(16);
    const lo = ((octets[2] << 8) | octets[3]).toString(16);
    working = `${working.slice(0, lastColon)}:${hi}:${lo}`;
  }
  const halves = working.split("::");
  if (halves.length > 2) return null;
  const left = halves[0] ? halves[0].split(":") : [];
  const right = halves.length === 2 && halves[1] ? halves[1].split(":") : [];
  const missing = halves.length === 2 ? 8 - (left.length + right.length) : 0;
  if ((halves.length === 1 && left.length !== 8) || missing < 0) return null;
  const words = [...left, ...Array(missing).fill("0"), ...right];
  if (words.length !== 8) return null;
  const nums = [];
  for (const w of words) {
    if (!/^[0-9a-f]{1,4}$/.test(w)) return null;
    nums.push(Number.parseInt(w, 16));
  }
  return nums;
}

export function isPublicUnicastIp(address) {
  if (typeof address !== "string" || !address) return false;
  const bare = address.replace(/^\[|\]$/g, "");
  const kind = isIP(bare);
  if (kind === 4) {
    const octets = parseIpv4Octets(bare);
    return Boolean(octets && isPublicUnicastIpv4Octets(octets));
  }
  if (kind !== 6) return false;
  if (bare.includes("%")) return false;
  const words = expandIpv6Words(bare);
  if (!words) return false;
  const allZeroPrefix = words[0] === 0 && words[1] === 0 && words[2] === 0 && words[3] === 0 && words[4] === 0;
  if (allZeroPrefix && words[5] === 0 && words[6] === 0 && (words[7] === 0 || words[7] === 1)) return false;
  if (allZeroPrefix && (words[5] === 0xffff || words[5] === 0)) {
    const octets = [(words[6] >> 8) & 0xff, words[6] & 0xff, (words[7] >> 8) & 0xff, words[7] & 0xff];
    return isPublicUnicastIpv4Octets(octets);
  }
  if (words[0] === 0x0064 && words[1] === 0xff9b) {
    const octets = [(words[6] >> 8) & 0xff, words[6] & 0xff, (words[7] >> 8) & 0xff, words[7] & 0xff];
    return isPublicUnicastIpv4Octets(octets);
  }
  if ((words[0] & 0xfe00) === 0xfc00) return false;
  if ((words[0] & 0xffc0) === 0xfe80) return false;
  if ((words[0] & 0xff00) === 0xff00) return false;
  if (words[0] === 0x2001 && words[1] === 0x0db8) return false;
  if (words[0] === 0x0100 && words[1] === 0 && words[2] === 0 && words[3] === 0) return false;
  return true;
}

function isProxyFakeIpv4(address) {
  const octets = typeof address === "string" ? parseIpv4Octets(address) : null;
  return Boolean(octets && octets[0] === 198 && (octets[1] === 18 || octets[1] === 19));
}

function isUniqueLocalIpv6(address) {
  if (typeof address !== "string" || isIP(address) !== 6) return false;
  const words = expandIpv6Words(address);
  return Boolean(words && (words[0] & 0xfe00) === 0xfc00);
}

export async function resolveVerifiedAddresses(hostname, lookupImpl = dns.promises.lookup) {
  let records;
  try {
    records = await lookupImpl(hostname, { all: true, verbatim: true });
  } catch (error) {
    throw networkGatewayError(`DNS resolution failed for ${hostname}: ${error?.message ?? error}`, "dns-failed");
  }
  const list = Array.isArray(records) ? records : records ? [records] : [];
  if (list.length === 0) {
    throw networkGatewayError(`DNS resolution returned no addresses for ${hostname}`, "dns-failed");
  }
  const behindFakeIpProxy = list.some((entry) => isProxyFakeIpv4(entry?.address));
  const usable = behindFakeIpProxy ? list.filter((entry) => !isUniqueLocalIpv6(entry?.address)) : list;
  for (const entry of usable) {
    if (!entry?.address || !(isPublicUnicastIp(entry.address) || isProxyFakeIpv4(entry.address))) {
      throw Object.assign(new Error(`DNS resolution for ${hostname} pointed to non-public address ${entry?.address ?? "unknown"}`), {
        code: "undeclared-network",
        host: hostname,
        reason: "dns-rebinding-denied",
      });
    }
  }
  return usable;
}
