import { useSyncExternalStore } from "react";
import { connection } from "./connection.ts";
import { DEMO_DESKTOP_ID, type RpcEndpoint } from "./demo/index.ts";
import { LockStateTracker } from "./lockQueue.ts";
import { Outbox, type OutboxEntry, type SendAnswer } from "./outbox.ts";
import { readOutbox, writeOutbox } from "./outboxStore.ts";
import { isScreenLockedCaps, isUnlockSensitiveCaps, type ReplyCapabilities } from "../ui/session/replyState.ts";

function newId(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(12));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

const busySessions = new Set<string>();
const lockState = new LockStateTracker();
const busyKey = (desktopId: string, provider: string, sessionId: string) => `${desktopId}\u0000${provider}\u0000${sessionId}`;

export const sendQueue = new Outbox({
  sender: (desktopId) => {
    const client = connection.rpcFor(desktopId);
    return client ? (params) => client.request<SendAnswer>("control.sendPrompt", params) : null;
  },
  save: (entries) => {
    if (connection.snapshot().demo) return;
    return writeOutbox(entries.filter((entry) => entry.desktopId !== DEMO_DESKTOP_ID));
  },
  newId,
  busy: (desktopId, provider, sessionId) => busySessions.has(busyKey(desktopId, provider, sessionId)),
  locked: (desktopId, provider, sessionId) => lockState.isLocked(desktopId, provider, sessionId),
});

export function markSessionsBusy(desktopId: string, sessions: readonly { provider: string; sessionId: string; light: string }[]): void {
  let freed = false;
  const working = new Set(sessions.filter((item) => item.light === "working").map((item) => busyKey(desktopId, item.provider, item.sessionId)));
  const prefix = `${desktopId}\u0000`;
  for (const key of [...busySessions]) {
    if (!key.startsWith(prefix) || working.has(key)) continue;
    busySessions.delete(key);
    freed = true;
  }
  for (const key of working) busySessions.add(key);
  if (freed) void sendQueue.flush();
}

export function markSessionLocked(
  desktopId: string,
  provider: string,
  sessionId: string,
  locked: boolean,
  unlockSensitive = false,
): void {
  const { changed, unlocked } = lockState.markSession(desktopId, provider, sessionId, locked, unlockSensitive);
  if (changed) sendQueue.notify();
  if (unlocked) void sendQueue.flush();
}

export function markDesktopLock(desktopId: string, locked: boolean): void {
  const { changed, unlocked } = lockState.markDesktop(desktopId, locked);
  if (changed) sendQueue.notify();
  if (unlocked) void sendQueue.flush();
}

const lockSubs = new Map<string, { client: RpcEndpoint; off: () => void }>();

function probeLockedSessions(desktopId: string, client: RpcEndpoint): void {
  const queuedKeys = new Set(
    sendQueue
      .entries()
      .filter((entry) => entry.desktopId === desktopId && entry.state === "queued")
      .map((entry) => `${entry.provider}\u0000${entry.sessionId}`),
  );
  if (!queuedKeys.size) return;
  for (const target of lockState.lockedForDesktop(desktopId)) {
    if (!queuedKeys.has(`${target.provider}\u0000${target.sessionId}`)) continue;
    void client
      .request<ReplyCapabilities>("control.capabilities", target)
      .then((caps) => {
        markSessionLocked(desktopId, target.provider, target.sessionId, isScreenLockedCaps(caps), isUnlockSensitiveCaps(caps));
      })
      .catch(() => undefined);
  }
}

function syncLockListeners(): void {
  const active = new Set<string>();
  for (const computer of connection.snapshot().computers) {
    if (computer.state !== "online") continue;
    const client = connection.rpcFor(computer.id);
    if (!client) continue;
    active.add(computer.id);
    const existing = lockSubs.get(computer.id);
    if (existing?.client === client) continue;
    existing?.off();
    const id = computer.id;
    const off = client.on("desktop.lock", (data) => {
      const locked = (data as { locked?: unknown } | null)?.locked === true;
      markDesktopLock(id, locked);
    });
    lockSubs.set(id, { client, off });
    probeLockedSessions(id, client);
  }
  for (const [id, sub] of [...lockSubs]) {
    if (active.has(id)) continue;
    sub.off();
    lockSubs.delete(id);
  }
}

let started = false;

export function startSendQueue(): void {
  if (started) return;
  started = true;
  void readOutbox().then((saved) => sendQueue.restore(saved));
  syncLockListeners();
  connection.subscribe(() => {
    syncLockListeners();
    if (connection.snapshot().computers.some((item) => item.state === "online")) void sendQueue.flush();
  });
  connection.onForget((id) => {
    lockSubs.get(id)?.off();
    lockSubs.delete(id);
    lockState.dropDesktop(id);
    sendQueue.dropDesktop(id);
  });
}

export function useSessionQueue(desktopId: string, provider: string, sessionId: string): OutboxEntry[] {
  const all = useSyncExternalStore(sendQueue.subscribe, sendQueue.entries);
  return all.filter((entry) => entry.desktopId === desktopId && entry.provider === provider && entry.sessionId === sessionId);
}
