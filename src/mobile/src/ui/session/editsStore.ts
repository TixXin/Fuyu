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

export function clearEdits(key: string): void {
  if (!snapshots.delete(key)) return;
  emit();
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
