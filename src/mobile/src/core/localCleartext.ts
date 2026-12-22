function parseIpv4(host: string): [number, number, number, number] | null {
  const parts = host.split(".");
  if (parts.length !== 4) return null;
  const nums: number[] = [];
  for (const part of parts) {
    if (!/^(0|[1-9]\d{0,2})$/.test(part)) return null;
    const n = Number(part);
    if (n > 255) return null;
    nums.push(n);
  }
  return [nums[0], nums[1], nums[2], nums[3]];
}

function isLocalIpv4(ip: [number, number, number, number]): boolean {
  const [a, b] = ip;
  if (a === 127) return true;
  if (a === 10) return true;
  if (a === 192 && b === 168) return true;
  if (a === 172 && b >= 16 && b <= 31) return true;
  if (a === 169 && b === 254) return true;
  if (a === 100 && b >= 64 && b <= 127) return true;
  return false;
}

function isLocalIpv6(raw: string): boolean {
  const zoneIdx = raw.indexOf("%");
  const host = zoneIdx >= 0 ? raw.slice(0, zoneIdx) : raw;
  if (host === "::1" || host === "0:0:0:0:0:0:0:1") return true;
  if (host.startsWith("::ffff:")) {
    const mapped = host.slice(7);
    const v4 = parseIpv4(mapped);
    if (v4) return isLocalIpv4(v4);
    const hexParts = mapped.split(":");
    if (hexParts.length === 2 && /^[0-9a-f]{1,4}$/.test(hexParts[0]) && /^[0-9a-f]{1,4}$/.test(hexParts[1])) {
      const hi = Number.parseInt(hexParts[0], 16);
      const lo = Number.parseInt(hexParts[1], 16);
      return isLocalIpv4([(hi >> 8) & 0xff, hi & 0xff, (lo >> 8) & 0xff, lo & 0xff]);
    }
    return false;
  }
  const first = host.split(":")[0];
  if (!first || !/^[0-9a-f]{1,4}$/.test(first)) return false;
  const head = Number.parseInt(first, 16);
  if ((head & 0xfe00) === 0xfc00) return true;
  if ((head & 0xffc0) === 0xfe80) return true;
  return false;
}

export function isLocalCleartextHost(rawHost: string): boolean {
  const trimmed = rawHost.trim().toLowerCase().replace(/^\[|\]$/g, "").replace(/\.$/, "");
  if (!trimmed) return false;
  if (trimmed === "localhost" || trimmed.endsWith(".local")) return true;
  const v4 = parseIpv4(trimmed);
  if (v4) return isLocalIpv4(v4);
  if (trimmed.includes(":")) return isLocalIpv6(trimmed);
  return false;
}

export function cleartextAllowed(rawUrl: string): boolean {
  let url: URL;
  try {
    url = new URL(rawUrl);
  } catch {
    return false;
  }
  return url.protocol !== "ws:" && url.protocol !== "http:" ? true : isLocalCleartextHost(url.hostname);
}
