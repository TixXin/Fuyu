export const DISCOVERY_PROTOCOL = "1";
export const DISCOVERY_SERVICE = "_fuyu-remote._tcp";

const ID = /^[A-Za-z0-9_-]{8,128}$/;
const KEY = /^[A-Za-z0-9_-]{40,256}$/;
const IPV4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/;
const MAX_ADDRESSES = 4;

function cleanName(name) {
  return String(name ?? "").replace(/[\u0000-\u001f]/g, "").slice(0, 64);
}

export function isPrivateIpv4(address) {
  const match = IPV4.exec(String(address));
  if (!match) return false;
  const [a, b, c, d] = match.slice(1).map(Number);
  if ([a, b, c, d].some((part) => part > 255)) return false;
  return a === 10 || (a === 172 && b >= 16 && b <= 31) || (a === 192 && b === 168);
}

export function discoveryTxt({ desktopId, name, publicKey }) {
  return [`v=${DISCOVERY_PROTOCOL}`, `id=${desktopId}`, `n=${cleanName(name)}`, `pk=${publicKey}`];
}

function txtFields(txt) {
  if (Array.isArray(txt)) {
    return Object.fromEntries(
      txt.map((entry) => {
        const text = String(entry);
        const at = text.indexOf("=");
        return at < 0 ? [text, ""] : [text.slice(0, at), text.slice(at + 1)];
      }),
    );
  }
  return txt && typeof txt === "object" ? txt : {};
}

export function readDiscovered({ txt, addresses, port }) {
  const fields = txtFields(txt);
  if (fields.v !== DISCOVERY_PROTOCOL || !ID.test(fields.id ?? "") || !KEY.test(fields.pk ?? "")) return null;
  if (!Number.isInteger(port) || port < 1 || port > 65535) return null;
  const lan = [...new Set((Array.isArray(addresses) ? addresses : []).filter(isPrivateIpv4))].slice(0, MAX_ADDRESSES).map((address) => `ws://${address}:${port}/ws`);
  if (!lan.length) return null;
  return { desktop: { id: fields.id, publicKey: fields.pk, name: cleanName(fields.n) }, endpoints: { lan, tailscale: [], relay: null } };
}
