import type { Endpoints } from "./client.ts";

export type LinkMode = "auto" | "direct" | "selfHost";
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
  const path = url.pathname === "/" || url.pathname === "" ? "/ws" : url.pathname.replace(/\/+$/, "");
  return `${scheme}//${url.host}${path}`;
}

export function readLinkSettings(value: unknown): LinkSettings {
  const record = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  const mode = record.mode === "direct" || record.mode === "selfHost" ? record.mode : "auto";
  const relayUrl = typeof record.relayUrl === "string" ? (normalizeRelayUrl(record.relayUrl) ?? "") : "";
  const accessCode = typeof record.accessCode === "string" ? record.accessCode.trim() : "";
  return { mode: mode === "selfHost" && !relayUrl ? "auto" : mode, relayUrl, accessCode };
}

export function relayRoom(endpoints: Endpoints | null | undefined): string | null {
  return endpoints?.relay?.room || null;
}

export function applyLinkSettings(endpoints: Endpoints, settings: LinkSettings): Endpoints {
  if (settings.mode === "direct") return { ...endpoints, relay: null };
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
