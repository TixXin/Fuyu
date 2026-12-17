import { MobileClient, readWakeTargets, type DesktopInfo, type Endpoints, type LastLink, type NetworkType, type WakeTarget } from "./client.ts";
import { ensureDevice, ensureIdentity } from "./identity.ts";
import { candidatesOf, errorCode } from "./link.ts";
import { syncPushKeys } from "./pushKeys.ts";
import type { LinkSettings } from "./selfHost.ts";
import { readJson, removeKey, writeJson } from "./storage.ts";

export const PAIRED_LIST_KEY = "fuyu.paired.v2";
export const PAIRED_LEGACY_KEY = "fuyu.paired.v1";
export const PENDING_UNPAIR_KEY = "fuyu.pending-unpair.v1";
export const FOCUS_KEY = "fuyu.focus.v1";

const UNPAIR_TIMEOUT_MS = 5000;
const UNPAIR_RETRY_MS = [1000, 3000, 8000, 15000, 30000];

export type PairedDesktop = { desktop: DesktopInfo; endpoints: Endpoints; pairedAt: number; onboarded: boolean; lastLink?: LastLink; lastSeenAt?: number; wake?: WakeTarget[] };
export type PendingUnpair = { desktop: DesktopInfo; endpoints: Endpoints; requestedAt: number; lastLink?: LastLink };
export type UnpairOutcome = "removed" | "queued" | "slow" | "unsupported";
export type UnpairAction = "done" | "retry" | "unsupported";

export type UnpairHost = {
  settings: () => LinkSettings;
  network: () => NetworkType;
  active: () => boolean;
  isPaired: (desktopId: string) => boolean;
  isPairingTarget: (desktopId: string) => boolean;
  notify: () => void;
  persist: (task: () => Promise<void>) => void;
  awaitPersist: () => Promise<void>;
};

function validPaired(value: unknown): value is PairedDesktop {
  const paired = value as PairedDesktop | null;
  return typeof paired?.desktop?.id === "string" && Boolean(paired.desktop.id) && typeof paired.endpoints === "object" && paired.endpoints !== null;
}

function validPendingUnpair(value: unknown): value is PendingUnpair {
  const entry = value as PendingUnpair | null;
  return (
    typeof entry?.desktop?.id === "string" &&
    Boolean(entry.desktop.id) &&
    typeof entry.desktop.publicKey === "string" &&
    Boolean(entry.desktop.publicKey) &&
    typeof entry.endpoints === "object" &&
    entry.endpoints !== null &&
    typeof entry.requestedAt === "number" &&
    Number.isFinite(entry.requestedAt)
  );
}

export function parsePairedList(list: unknown, legacy: unknown): PairedDesktop[] {
  const source = Array.isArray(list) ? list : legacy ? [legacy] : [];
  const seen = new Set<string>();
  const out: PairedDesktop[] = [];
  for (const item of source) {
    if (!validPaired(item) || seen.has(item.desktop.id)) continue;
    seen.add(item.desktop.id);
    const wake = readWakeTargets(item.wake);
    if (wake.length > 0) {
      out.push({ ...item, wake });
    } else if ("wake" in item) {
      const { wake: _drop, ...rest } = item;
      out.push(rest);
    } else {
      out.push(item);
    }
  }
  return out;
}

export function parsePendingUnpairs(raw: unknown, pairedIds?: ReadonlySet<string>): PendingUnpair[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const out: PendingUnpair[] = [];
  for (const item of raw) {
    if (!validPendingUnpair(item) || seen.has(item.desktop.id) || pairedIds?.has(item.desktop.id)) continue;
    seen.add(item.desktop.id);
    out.push(item);
  }
  return out;
}

export function addPendingUnpair(list: readonly PendingUnpair[], entry: PendingUnpair): PendingUnpair[] {
  return [...list.filter((item) => item.desktop.id !== entry.desktop.id), entry];
}

export function dropPendingUnpair(list: readonly PendingUnpair[], desktopId: string): PendingUnpair[] {
  return list.filter((item) => item.desktop.id !== desktopId);
}

export function classifyUnpairError(code: string): UnpairAction {
  if (code === "NOT_PAIRED" || code === "DENIED") return "done";
  if (code === "UNKNOWN_METHOD") return "unsupported";
  return "retry";
}

export function isPendingUnpairValid(list: readonly PendingUnpair[], desktopId: string, requestedAt: number, pairedIds: ReadonlySet<string>): boolean {
  if (pairedIds.has(desktopId)) return false;
  return list.some((item) => item.desktop.id === desktopId && item.requestedAt === requestedAt);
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

export function resolveInitialFocus(list: readonly PairedDesktop[], storedId: unknown): string | null {
  if (typeof storedId === "string" && list.some((item) => item.desktop.id === storedId)) return storedId;
  return list[0]?.desktop.id ?? null;
}

export async function readFocusId(): Promise<string | null> {
  const raw = await readJson<unknown>(FOCUS_KEY);
  return typeof raw === "string" && raw ? raw : null;
}

export async function writeFocusId(id: string | null): Promise<void> {
  if (!id) {
    await removeKey(FOCUS_KEY);
    return;
  }
  await writeJson(FOCUS_KEY, id);
}

export async function readPendingUnpairs(pairedIds?: ReadonlySet<string>): Promise<PendingUnpair[]> {
  const raw = await readJson<unknown>(PENDING_UNPAIR_KEY);
  const parsed = parsePendingUnpairs(raw, pairedIds);
  if (Array.isArray(raw) && parsed.length !== raw.length) await writeJson(PENDING_UNPAIR_KEY, parsed);
  return parsed;
}

export async function writePendingUnpairs(list: readonly PendingUnpair[]): Promise<void> {
  if (list.length === 0) {
    await removeKey(PENDING_UNPAIR_KEY);
    return;
  }
  await writeJson(PENDING_UNPAIR_KEY, list);
}

export class PendingUnpairQueue {
  private entries = new Map<string, PendingUnpair>();
  private clients = new Map<string, MobileClient>();
  private retryTimer: ReturnType<typeof setTimeout> | null = null;
  private attempt = 0;
  private flushing = false;
  private readonly host: UnpairHost;

  constructor(host: UnpairHost) {
    this.host = host;
  }

  ids(): string[] {
    return [...this.entries.keys()];
  }

  get size(): number {
    return this.entries.size;
  }

  get(desktopId: string): PendingUnpair | undefined {
    return this.entries.get(desktopId);
  }

  load(list: readonly PendingUnpair[]) {
    for (const entry of list) this.entries.set(entry.desktop.id, entry);
  }

  enqueue(entry: PendingUnpair) {
    this.entries.set(entry.desktop.id, entry);
  }

  delete(desktopId: string): boolean {
    const removed = this.entries.delete(desktopId);
    if (removed && this.entries.size === 0) this.clearRetry();
    return removed;
  }

  save() {
    const list = [...this.entries.values()];
    this.host.persist(() => writePendingUnpairs(list));
  }

  cancelClient(desktopId: string) {
    const inflight = this.clients.get(desktopId);
    if (!inflight) return;
    this.clients.delete(desktopId);
    inflight.close();
  }

  pause() {
    this.clearRetry();
    for (const client of this.clients.values()) client.close();
    this.clients.clear();
  }

  resume() {
    if (this.entries.size === 0 || !this.host.active()) return;
    this.attempt = 0;
    void this.flush();
  }

  schedule(resetAttempt = false) {
    if (resetAttempt) this.attempt = 0;
    if (!this.host.active() || this.retryTimer || this.entries.size === 0) return;
    const delay = UNPAIR_RETRY_MS[Math.min(this.attempt, UNPAIR_RETRY_MS.length - 1)];
    this.attempt += 1;
    const timer = setTimeout(() => {
      this.retryTimer = null;
      void this.flush();
    }, delay);
    (timer as { unref?: () => void }).unref?.();
    this.retryTimer = timer;
  }

  async flush(): Promise<void> {
    if (this.flushing || !this.host.active() || this.entries.size === 0) return;
    this.clearRetry();
    this.flushing = true;
    try {
      for (const entry of [...this.entries.values()]) {
        if (!this.host.active()) break;
        if (this.host.isPaired(entry.desktop.id)) {
          this.delete(entry.desktop.id);
          this.save();
          this.host.notify();
          continue;
        }
        if (this.host.isPairingTarget(entry.desktop.id)) continue;
        await this.tryEntry(entry);
      }
    } finally {
      this.flushing = false;
      await this.host.awaitPersist();
      if (this.entries.size > 0 && this.host.active()) this.schedule();
    }
  }

  async tryEntry(entry: PendingUnpair, once = false): Promise<void> {
    const desktopId = entry.desktop.id;
    const valid = () =>
      !this.host.isPairingTarget(desktopId) &&
      !this.host.isPaired(desktopId) &&
      (once || this.entries.get(desktopId)?.requestedAt === entry.requestedAt);
    if (!valid()) return;
    let client: MobileClient | null = null;
    try {
      const [identity, device] = await Promise.all([ensureIdentity(), ensureDevice()]);
      if (!valid()) return;
      client = new MobileClient({ identity, deviceId: device.id, deviceName: device.name, desktop: entry.desktop });
      this.clients.set(desktopId, client);
      await client.connect(candidatesOf(entry.endpoints, this.host.settings(), this.host.network(), entry.lastLink));
      if (!valid()) return;
      await client.request("device.unpair", {}, { timeoutMs: UNPAIR_TIMEOUT_MS });
      this.dropIfSame(desktopId, entry.requestedAt);
    } catch (error) {
      if (!valid()) return;
      const action = classifyUnpairError(errorCode(error));
      if (action === "done" || action === "unsupported") this.dropIfSame(desktopId, entry.requestedAt);
    } finally {
      if (client && this.clients.get(desktopId) === client) this.clients.delete(desktopId);
      client?.close();
    }
  }

  private dropIfSame(desktopId: string, requestedAt: number) {
    if (this.entries.get(desktopId)?.requestedAt !== requestedAt) return;
    this.delete(desktopId);
    this.save();
    this.host.notify();
  }

  private clearRetry() {
    if (this.retryTimer) clearTimeout(this.retryTimer);
    this.retryTimer = null;
  }
}

export async function requestRemoteUnpair(client: MobileClient | null, lastError: string | null): Promise<UnpairOutcome> {
  if (client) {
    try {
      await client.request("device.unpair", {}, { timeoutMs: UNPAIR_TIMEOUT_MS });
      return "removed";
    } catch (error) {
      const code = errorCode(error);
      const action = classifyUnpairError(code);
      if (action === "done") return "removed";
      if (action === "unsupported") return "unsupported";
      return code === "TIMEOUT" ? "slow" : "queued";
    }
  }
  return lastError === "NOT_PAIRED" ? "removed" : "queued";
}
