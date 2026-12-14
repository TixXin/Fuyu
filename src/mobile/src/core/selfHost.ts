import { hostedAvailable, hostedRelayUrl, OFFICIAL_RELAY_URL, type Endpoints } from "./client.ts";
import { isLocalCleartextHost } from "./localCleartext.ts";

export type LinkMode = "auto" | "direct" | "selfHost" | "hosted";
export type LinkSettings = { mode: LinkMode; relayUrl: string; accessCode: string };

export const DEFAULT_LINK: LinkSettings = { mode: "auto", relayUrl: "", accessCode: "" };

const SCHEMES: Record<string, string> = { "ws:": "ws:", "wss:": "wss:", "http:": "ws:", "https:": "wss:" };

export function normalizeRelayUrl(input: string): string | null {
  const text = input.trim();
  if (!text || /\s/.test(text)) return null;
  const withScheme = /^[a-z][a-z0-9+.-]*:\/\//i.test(text) ? text : `wss://${text}`;
  let url: URL;
  try {
    url = new URL(withScheme);
  } catch {
    return null;
  }
  const scheme = SCHEMES[url.protocol];
  if (!scheme || !url.hostname || url.search || url.hash || url.username || url.password) return null;
  if (scheme === "ws:" && !isLocalCleartextHost(url.hostname)) return null;
  const path = url.pathname === "/" || url.pathname === "" ? "/ws" : url.pathname.replace(/\/+$/, "");
  return `${scheme}//${url.host}${path}`;
}

export function readLinkSettings(value: unknown, hostedUrl: string = OFFICIAL_RELAY_URL): LinkSettings {
  const record = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  const mode = record.mode === "direct" || record.mode === "selfHost" || (record.mode === "hosted" && hostedAvailable(hostedUrl)) ? record.mode : "auto";
  const relayUrl = typeof record.relayUrl === "string" ? (normalizeRelayUrl(record.relayUrl) ?? "") : "";
  const accessCode = typeof record.accessCode === "string" ? record.accessCode.trim() : "";
  return { mode: mode === "selfHost" && !relayUrl ? "auto" : mode, relayUrl, accessCode };
}

export function relayRoom(endpoints: Endpoints | null | undefined): string | null {
  return endpoints?.relay?.room || null;
}

export function applyLinkSettings(endpoints: Endpoints, settings: LinkSettings, hostedUrl: string = OFFICIAL_RELAY_URL): Endpoints {
  if (settings.mode === "direct") return { ...endpoints, relay: null };
  if (settings.mode === "hosted") {
    const room = relayRoom(endpoints);
    const url = hostedRelayUrl(hostedUrl);
    return room && url ? { ...endpoints, relay: { url, room } } : { ...endpoints, relay: null };
  }
  if (settings.mode !== "selfHost") return endpoints;
  const room = relayRoom(endpoints);
  if (!room || !settings.relayUrl) return { ...endpoints, relay: null };
  return { ...endpoints, relay: { url: settings.relayUrl, room, ...(settings.accessCode ? { accessCode: settings.accessCode } : {}) } };
}

export function reachableFrom(endpoints: Endpoints, pageProtocol: string | undefined): Endpoints {
  if (pageProtocol !== "https:") return endpoints;
  const secure = (url: string) => url.startsWith("wss://");
  return { lan: endpoints.lan.filter(secure), tailscale: endpoints.tailscale.filter(secure), relay: endpoints.relay && secure(endpoints.relay.url) ? endpoints.relay : null };
}

export type RelayErrorKey = "relayErrBusy" | "relayErrLimit" | "relayErrDevices" | "relayErrIdle";
export type RelayErrorTitleKey = "relayErrBusyTitle" | "relayErrLimitTitle" | "relayErrDevicesTitle" | "relayErrIdleTitle";

const RELAY_ERRORS: Record<string, RelayErrorKey> = {
  RELAY_BUSY: "relayErrBusy",
  RATE_LIMITED: "relayErrLimit",
  IP_LIMIT: "relayErrLimit",
  DEVICE_LIMIT: "relayErrDevices",
  ROOM_FULL: "relayErrDevices",
  ROOM_CAPACITY: "relayErrBusy",
  ROOM_IDLE: "relayErrIdle",
};

const RELAY_TITLES: Record<RelayErrorKey, RelayErrorTitleKey> = {
  relayErrBusy: "relayErrBusyTitle",
  relayErrLimit: "relayErrLimitTitle",
  relayErrDevices: "relayErrDevicesTitle",
  relayErrIdle: "relayErrIdleTitle",
};

export function relayErrorKey(code: string | null | undefined): RelayErrorKey | null {
  return code ? (RELAY_ERRORS[code] ?? null) : null;
}

export function relayErrorNotice(code: string | null | undefined): { titleKey: RelayErrorTitleKey; bodyKey: RelayErrorKey } | null {
  const bodyKey = relayErrorKey(code);
  return bodyKey ? { titleKey: RELAY_TITLES[bodyKey], bodyKey } : null;
}

export function pickRelayError(computers: readonly { state: string; error?: string | null }[]): string | null {
  let idle: string | null = null;
  for (const item of computers) {
    if (item.state === "online" || item.state === "connecting") continue;
    const key = relayErrorKey(item.error);
    if (!key) continue;
    if (key !== "relayErrIdle") return item.error ?? null;
    idle ??= item.error ?? null;
  }
  return idle;
}
