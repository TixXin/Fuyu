import { useSyncExternalStore } from "react";
import type { Message } from "./MessageView.tsx";

export type EditsSnapshot = {
  key: string;
  messages: Message[] | null;
  canLoadEarlier: boolean;
  earlierLimited: boolean;
  loadingEarlier: boolean;
  loadEarlier: () => void;
};

const snapshots = new Map<string, EditsSnapshot>();
const listeners = new Set<() => void>();

function emit() {
  for (const listener of [...listeners]) listener();
}

export function editsKey(desktopId: string | null | undefined, provider: string, sessionId: string): string {
  return `${desktopId ?? ""}:${provider}:${sessionId}`;
}

export function publishEdits(snapshot: EditsSnapshot): void {
  snapshots.set(snapshot.key, snapshot);
  emit();
}

export function getEditsSnapshot(key: string): EditsSnapshot | null {
  return snapshots.get(key) ?? null;
}

const holders = new Map<string, number>();

export function retainEdits(key: string): () => void {
  holders.set(key, (holders.get(key) ?? 0) + 1);
  let released = false;
  return () => {
    if (released) return;
    released = true;
    const left = (holders.get(key) ?? 1) - 1;
    if (left > 0) {
      holders.set(key, left);
      return;
    }
    holders.delete(key);
    if (snapshots.delete(key)) emit();
  };
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function useEditsSnapshot(key: string): EditsSnapshot | null {
  return useSyncExternalStore(
    subscribe,
    () => getEditsSnapshot(key),
    () => null,
  );
}
