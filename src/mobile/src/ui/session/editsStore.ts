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

let current: EditsSnapshot | null = null;
const listeners = new Set<() => void>();

function emit() {
  for (const listener of [...listeners]) listener();
}

export function editsKey(desktopId: string | null | undefined, provider: string, sessionId: string): string {
  return `${desktopId ?? ""}:${provider}:${sessionId}`;
}

export function publishEdits(snapshot: EditsSnapshot): void {
  current = snapshot;
  emit();
}

export function clearEdits(key: string): void {
  if (current?.key !== key) return;
  current = null;
  emit();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function useEditsSnapshot(key: string): EditsSnapshot | null {
  const snapshot = useSyncExternalStore(subscribe, () => current, () => null);
  return snapshot?.key === key ? snapshot : null;
}
