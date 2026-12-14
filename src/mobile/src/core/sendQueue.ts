import { useSyncExternalStore } from "react";
import { connection } from "./connection.ts";
import { DEMO_DESKTOP_ID } from "./demo/index.ts";
import { Outbox, type OutboxEntry, type SendAnswer } from "./outbox.ts";
import { readOutbox, writeOutbox } from "./outboxStore.ts";

function newId(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(12));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

const busySessions = new Set<string>();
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

let started = false;

export function startSendQueue(): void {
  if (started) return;
  started = true;
  void readOutbox().then((saved) => sendQueue.restore(saved));
  connection.subscribe(() => {
    if (connection.snapshot().computers.some((item) => item.state === "online")) void sendQueue.flush();
  });
  connection.onForget((id) => sendQueue.dropDesktop(id));
}

export function useSessionQueue(desktopId: string, provider: string, sessionId: string): OutboxEntry[] {
  const all = useSyncExternalStore(sendQueue.subscribe, sendQueue.entries);
  return all.filter((entry) => entry.desktopId === desktopId && entry.provider === provider && entry.sessionId === sessionId);
}
