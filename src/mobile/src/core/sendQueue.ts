import { useSyncExternalStore } from "react";
import { connection } from "./connection.ts";
import { DEMO_DESKTOP_ID, type RpcEndpoint } from "./demo/index.ts";
import { dropDesktopAttachmentSupport } from "./desktopAttachmentCaps.ts";
import { LockStateTracker } from "./lockQueue.ts";
import { Outbox, type OutboxEntry, type OutboxParams, type SendAnswer } from "./outbox.ts";
import { cleanupOutboxAttachments, pruneOrphanOutboxAttachments, sourceFromOutboxAttachment } from "./outboxAttachmentFiles.ts";
import { readOutbox, writeOutbox } from "./outboxStore.ts";
import { uploadSessionAttachment } from "./sessionAttachments.ts";
import { isScreenLockedCaps, isUnlockSensitiveCaps, type ReplyCapabilities } from "../ui/session/replyState.ts";
import { sentAttachments } from "../ui/session/sentAttachments.ts";

function newId(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(12));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

const busySessions = new Set<string>();
const lockState = new LockStateTracker();
const busyKey = (desktopId: string, provider: string, sessionId: string) => `${desktopId}\u0000${provider}\u0000${sessionId}`;

async function deliverEntry(
  client: RpcEndpoint,
  params: OutboxParams,
  entry: OutboxEntry,
  isDemo: boolean,
): Promise<SendAnswer> {
  const attachments = entry.attachments;
  if (!attachments?.length) {
    return client.request<SendAnswer>("control.sendPrompt", params);
  }
  const call = (method: string, reqParams?: Record<string, unknown>) => client.request(method, reqParams);
  const refs: { id: string; name: string }[] = [];
  for (const att of attachments) {
    if (att.uploadedId) {
      refs.push({ id: att.uploadedId, name: att.name });
      continue;
    }
    const source = await sourceFromOutboxAttachment(att, isDemo);
    const uploaded = await uploadSessionAttachment(
      call,
      { provider: entry.provider, sessionId: entry.sessionId },
      source,
      { mime: att.mime, kind: att.kind },
    );
    att.uploadedId = uploaded.id;
    refs.push({ id: uploaded.id, name: uploaded.name });
  }
  try {
    const answer = await client.request<SendAnswer>("control.sendPrompt", { ...params, attachments: refs });
    if (answer?.errorCode === "ATTACHMENT_EXPIRED" || answer?.errorCode === "ATTACHMENT_NOT_FOUND") {
      for (const att of attachments) delete att.uploadedId;
    }
    return answer;
  } catch (error) {
    const code = (error as { code?: unknown } | null)?.code;
    if (code === "ATTACHMENT_EXPIRED" || code === "ATTACHMENT_NOT_FOUND") {
      for (const att of attachments) delete att.uploadedId;
    }
    throw error;
  }
}

export const sendQueue = new Outbox({
  sender: (desktopId) => {
    const client = connection.rpcFor(desktopId);
    const isDemo = desktopId === DEMO_DESKTOP_ID || connection.snapshot().demo;
    return client ? (params, entry) => deliverEntry(client, params, entry, isDemo) : null;
  },
  save: (entries) => {
    if (connection.snapshot().demo) return;
    return writeOutbox(entries.filter((entry) => entry.desktopId !== DEMO_DESKTOP_ID));
  },
  cleanup: (entries) => cleanupOutboxAttachments(entries),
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
  if (freed) void sendQueue.flush(desktopId);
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
  if (unlocked) void sendQueue.flush(desktopId);
}

export function markDesktopLock(desktopId: string, locked: boolean): void {
  const { changed, unlocked } = lockState.markDesktop(desktopId, locked);
  if (changed) sendQueue.notify();
  if (unlocked) void sendQueue.flush(desktopId);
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
  void readOutbox()
    .then((saved) => {
      sendQueue.restore(saved);
      pruneOrphanOutboxAttachments(sendQueue.entries());
    })
    .catch(() => undefined);
  syncLockListeners();
  connection.subscribe(() => {
    syncLockListeners();
    if (connection.snapshot().computers.some((item) => item.state === "online")) void sendQueue.flush();
  });
  connection.onForget((id) => {
    lockSubs.get(id)?.off();
    lockSubs.delete(id);
    lockState.dropDesktop(id);
    dropDesktopAttachmentSupport(id);
    sentAttachments.dropDesktop(id);
    sendQueue.dropDesktop(id);
    if (!sendQueue.entries().length && !connection.snapshot().demo) void writeOutbox([]);
  });
}

export const STOP_WAIT_MS = 20_000;

export async function stopAndSend(entry: OutboxEntry, schedule: (run: () => void, ms: number) => unknown = setTimeout): Promise<void> {
  const client = connection.rpcFor(entry.desktopId);
  if (!client || entry.state !== "queued") return;
  sendQueue.markStopping(entry.id);
  schedule(() => sendQueue.stopTimedOut(entry.id), STOP_WAIT_MS);
  try {
    const answer = await client.request<{ stopped?: boolean }>("control.interrupt", { provider: entry.provider, sessionId: entry.sessionId });
    if (answer?.stopped !== true) sendQueue.stopTimedOut(entry.id);
  } catch {
    sendQueue.stopTimedOut(entry.id);
  }
}

export function useSessionQueue(desktopId: string, provider: string, sessionId: string): OutboxEntry[] {
  const all = useSyncExternalStore(sendQueue.subscribe, sendQueue.entries);
  return all.filter((entry) => entry.desktopId === desktopId && entry.provider === provider && entry.sessionId === sessionId);
}
