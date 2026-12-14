export const OFFICIAL_RELAY_URL = "";

export function hostedRelayUrl(url = OFFICIAL_RELAY_URL) {
  if (typeof url !== "string" || url.trim() === "" || url.length > 512) return "";
  try {
    const parsed = new URL(url.trim());
    const secure = parsed.protocol === "wss:" || parsed.protocol === "https:";
    if (!secure || !parsed.hostname || parsed.search || parsed.hash || parsed.username || parsed.password) return "";
    const path = parsed.pathname === "/" || parsed.pathname === "" ? "/ws" : parsed.pathname.replace(/\/+$/, "");
    return `wss://${parsed.host}${path}`;
  } catch {
    return "";
  }
}

export function hostedAvailable(url = OFFICIAL_RELAY_URL) {
  return hostedRelayUrl(url) !== "";
}

export function hostedPushGateway(url = OFFICIAL_RELAY_URL) {
  const relay = hostedRelayUrl(url);
  if (!relay) return "";
  const parsed = new URL(relay.replace(/^wss:/, "https:"));
  return `${parsed.origin}${parsed.pathname.replace(/\/ws$/, "")}`;
}
