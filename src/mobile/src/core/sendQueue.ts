import { useSyncExternalStore } from "react";
import { connection } from "./connection.ts";
import { Outbox, type OutboxEntry, type SendAnswer } from "./outbox.ts";
import { readOutbox, writeOutbox } from "./outboxStore.ts";

function newId(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(12));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

const busySessions = new Set<string>();
const busyKey = (provider: string, sessionId: string) => `${provider}\u0000${sessionId}`;

export const sendQueue = new Outbox({
  sender: () => {
    const client = connection.rpc;
    return client ? (params) => client.request<SendAnswer>("control.sendPrompt", params) : null;
  },
  desktopId: () => connection.snapshot().paired?.desktop.id ?? null,
  save: writeOutbox,
  newId,
  busy: (provider, sessionId) => busySessions.has(busyKey(provider, sessionId)),
});

export function markSessionsBusy(sessions: readonly { provider: string; sessionId: string; light: string }[]): void {
  let freed = false;
  const working = new Set(sessions.filter((item) => item.light === "working").map((item) => busyKey(item.provider, item.sessionId)));
  for (const key of [...busySessions]) {
    if (working.has(key)) continue;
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
    if (connection.rpc) void sendQueue.flush();
  });
}

export function useSessionQueue(provider: string, sessionId: string): OutboxEntry[] {
  const all = useSyncExternalStore(sendQueue.subscribe, sendQueue.entries);
  return all.filter((entry) => entry.provider === provider && entry.sessionId === sessionId);
}
