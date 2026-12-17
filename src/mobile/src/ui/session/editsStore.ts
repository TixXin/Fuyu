import { useSyncExternalStore } from "react";
import type { Message } from "./MessageView.tsx";

export type EditsSnapshot = {
  messages: Message[] | null;
  canLoadEarlier: boolean;
  earlierLimited: boolean;
  loadingEarlier: boolean;
  loadEarlier: () => void;
};

type Holder = { snapshot: EditsSnapshot | null };

export type EditsHolder = { publish: (snapshot: EditsSnapshot) => void; release: () => void };

const stacks = new Map<string, Holder[]>();
const listeners = new Set<() => void>();

function emit() {
  for (const listener of [...listeners]) listener();
}

export function editsKey(desktopId: string | null | undefined, provider: string, sessionId: string): string {
  return `${desktopId ?? ""}:${provider}:${sessionId}`;
}

export function getEditsSnapshot(key: string): EditsSnapshot | null {
  const stack = stacks.get(key);
  return stack && stack.length > 0 ? stack[stack.length - 1].snapshot : null;
}

export function retainEdits(key: string): EditsHolder {
  const holder: Holder = { snapshot: null };
  stacks.set(key, [...(stacks.get(key) ?? []), holder]);
  let released = false;
  return {
    publish(snapshot) {
      if (released) return;
      holder.snapshot = snapshot;
      emit();
    },
    release() {
      if (released) return;
      released = true;
      const left = (stacks.get(key) ?? []).filter((item) => item !== holder);
      if (left.length > 0) stacks.set(key, left);
      else stacks.delete(key);
      emit();
    },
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
