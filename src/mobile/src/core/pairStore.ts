import type { DesktopInfo, Endpoints, LastLink } from "./client.ts";
import { syncPushKeys } from "./pushKeys.ts";
import { readJson, removeKey, writeJson } from "./storage.ts";

export const PAIRED_LIST_KEY = "fuyu.paired.v2";
export const PAIRED_LEGACY_KEY = "fuyu.paired.v1";

export type PairedDesktop = { desktop: DesktopInfo; endpoints: Endpoints; pairedAt: number; onboarded: boolean; lastLink?: LastLink; lastSeenAt?: number };

function validPaired(value: unknown): value is PairedDesktop {
  const paired = value as PairedDesktop | null;
  return typeof paired?.desktop?.id === "string" && Boolean(paired.desktop.id) && typeof paired.endpoints === "object" && paired.endpoints !== null;
}

export function parsePairedList(list: unknown, legacy: unknown): PairedDesktop[] {
  const source = Array.isArray(list) ? list : legacy ? [legacy] : [];
  const seen = new Set<string>();
  const out: PairedDesktop[] = [];
  for (const item of source) {
    if (!validPaired(item) || seen.has(item.desktop.id)) continue;
    seen.add(item.desktop.id);
    out.push(item);
  }
  return out;
}

export async function readPairedList(): Promise<PairedDesktop[]> {
  const [list, legacy] = await Promise.all([readJson<unknown>(PAIRED_LIST_KEY), readJson<unknown>(PAIRED_LEGACY_KEY)]);
  const parsed = parsePairedList(list, legacy);
  if (!Array.isArray(list) && legacy) {
    await writeJson(PAIRED_LIST_KEY, parsed);
    await removeKey(PAIRED_LEGACY_KEY);
  }
  void syncPushKeys(parsed);
  return parsed;
}

export async function writePairedList(list: readonly PairedDesktop[]): Promise<void> {
  await writeJson(PAIRED_LIST_KEY, list);
  void syncPushKeys(list);
}
