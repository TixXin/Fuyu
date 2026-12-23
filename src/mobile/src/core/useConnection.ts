import { useSyncExternalStore } from "react";
import type { TextKey } from "../i18n/zh.ts";
import { connection, type ConnectionSnapshot } from "./connection.ts";
import { relayErrorKey } from "./selfHost.ts";

const KNOWN = new Set(["NOT_PAIRING", "BAD_PAYLOAD", "EXPIRED", "NO_ENDPOINT", "NO_LINK", "NOT_PAIRED", "RECORDS_UNREADABLE", "TOO_MANY", "TIMEOUT", "REJECTED", "BUSY", "PAIR_SCAN", "PAIR_MISMATCH", "PAIR_LIMIT", "REPLACE_NEEDED", "WEB_SHARED_ORIGIN", "WEB_KEY_UNREADABLE", "WEB_KEY_NOT_KEPT"]);

export function useConnection(): ConnectionSnapshot {
  return useSyncExternalStore(connection.subscribe, connection.snapshot, connection.snapshot);
}

export function errorKey(code: string | null): TextKey | null {
  if (!code) return null;
  const relay = relayErrorKey(code);
  if (relay) return relay;
  return (KNOWN.has(code) ? `err${code}` : "errFAILED") as TextKey;
}

export function linkKey(link: string | null): TextKey {
  return link === "tailscale" ? "linkTailscale" : link === "relay" ? "linkRelay" : "linkLan";
}
