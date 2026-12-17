export type LinkCheck =
  | { kind: "web"; scheme: "http" | "https"; host: string; unicode: boolean; url: string; shown?: string }
  | { kind: "mail"; address: string }
  | { kind: "blocked"; reason: "scheme" | "credentials" | "invalid" };

const URL_MAX = 2048;
const HOST_MAX = 253;
const WEB = /^(https?):\/\/([^/?#\\]*)/i;
const BAD_CHAR = /[\u0000-\u0020\u007f-\u009f\u2028\u2029]/;
const INVISIBLE = /\p{Default_Ignorable_Code_Point}/u;
const INVISIBLE_ALL = /\p{Default_Ignorable_Code_Point}/gu;
const ASCII_HOST = /^[a-z0-9._-]+$/;
const BASE = 36;

function digit(value: number): string {
  return String.fromCharCode(value < 26 ? value + 97 : value + 22);
}

function adapt(delta: number, count: number, first: boolean): number {
  let value = first ? Math.floor(delta / 700) : delta >> 1;
  value += Math.floor(value / count);
  let k = 0;
  while (value > 455) {
    value = Math.floor(value / 35);
    k += BASE;
  }
  return k + Math.floor((36 * value) / (value + 38));
}

export function toPunycode(label: string): string {
  const points = Array.from(label, (char) => char.codePointAt(0) ?? 0);
  const basic = points.filter((code) => code < 0x80);
  let out = basic.map((code) => String.fromCharCode(code)).join("");
  let handled = basic.length;
  if (handled) out += "-";
  let n = 128;
  let delta = 0;
  let bias = 72;
  while (handled < points.length) {
    const next = Math.min(...points.filter((code) => code >= n));
    delta += (next - n) * (handled + 1);
    n = next;
    for (const code of points) {
      if (code < n) delta += 1;
      if (code !== n) continue;
      let q = delta;
      for (let k = BASE; ; k += BASE) {
        const t = k <= bias ? 1 : k >= bias + 26 ? 26 : k - bias;
        if (q < t) break;
        out += digit(t + ((q - t) % (BASE - t)));
        q = Math.floor((q - t) / (BASE - t));
      }
      out += digit(q);
      bias = adapt(delta, handled + 1, handled === basic.length);
      delta = 0;
      handled += 1;
    }
    delta += 1;
    n += 1;
  }
  return out;
}

function hostOf(rawHost: string): { host: string; unicode: boolean } | null {
  const bracket = /^\[[0-9a-fA-F:.]+\](?::(\d{1,5}))?$/.exec(rawHost);
  if (bracket) return Number(bracket[1] ?? 0) > 65535 ? null : { host: rawHost.toLowerCase(), unicode: false };
  const colon = rawHost.lastIndexOf(":");
  const port = colon >= 0 ? rawHost.slice(colon + 1) : "";
  const name = colon >= 0 ? rawHost.slice(0, colon) : rawHost;
  if (colon >= 0 && (!/^\d{1,5}$/.test(port) || Number(port) > 65535)) return null;
  const lower = name.normalize("NFKC").replace(/[\u3002\uff0e\uff61]/g, ".").toLowerCase().replace(/\.$/, "");
  if (!lower || lower.startsWith(".") || lower.includes("..")) return null;
  let unicode = false;
  const labels = lower.split(".").map((label) => {
    if (/^[\u0000-\u007f]*$/.test(label)) return label;
    unicode = true;
    return `xn--${toPunycode(label.normalize("NFC"))}`;
  });
  const ascii = labels.join(".");
  if (ascii.length > HOST_MAX || !ASCII_HOST.test(ascii)) return null;
  return { host: colon >= 0 ? `${ascii}:${port}` : ascii, unicode };
}

export function inspectLink(raw: unknown): LinkCheck {
  if (typeof raw !== "string") return { kind: "blocked", reason: "invalid" };
  const url = raw.trim();
  if (url.length > URL_MAX) return { kind: "blocked", reason: "invalid" };
  if (/^mailto:/i.test(url)) {
    const address = url.slice(7).split("?")[0];
    return address && !BAD_CHAR.test(address) && !INVISIBLE.test(address) && address.length <= 254 ? { kind: "mail", address } : { kind: "blocked", reason: "invalid" };
  }
  const match = WEB.exec(url);
  if (!match) return { kind: "blocked", reason: "scheme" };
  if (BAD_CHAR.test(url) || url.includes("\\")) return { kind: "blocked", reason: "invalid" };
  const authority = match[2];
  if (INVISIBLE.test(authority)) return { kind: "blocked", reason: "invalid" };
  if (authority.includes("@")) return { kind: "blocked", reason: "credentials" };
  const host = hostOf(authority);
  if (!host) return { kind: "blocked", reason: "invalid" };
  const rest = url.slice(match[0].length).replace(INVISIBLE_ALL, (char) => `⟨U+${(char.codePointAt(0) ?? 0).toString(16).toUpperCase().padStart(4, "0")}⟩`);
  const display = `${url.slice(0, match[1].length + 3)}${host.host}${rest}`;
  const shown = host.host !== authority.toLowerCase() || rest !== url.slice(match[0].length) ? display : undefined;
  return { kind: "web", scheme: match[1].toLowerCase() as "http" | "https", host: host.host, unicode: host.unicode, url, ...(shown ? { shown } : {}) };
}
