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

export type EditsParts = { desktopId: string; provider: string; sessionId: string };

const stacks = new Map<string, Holder[]>();
const partsOf = new Map<string, EditsParts>();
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

export function resolveEditsDesktop(paramDesktopId: string | null | undefined, knownDesktopId: string | null, provider: string, sessionId: string): string | null {
  if (paramDesktopId) return knownDesktopId;
  const found = new Set<string>();
  for (const [key, parts] of partsOf) {
    if (parts.provider === provider && parts.sessionId === sessionId && getEditsSnapshot(key)) found.add(parts.desktopId);
  }
  return found.size === 1 ? [...found][0] : null;
}

export function retainEdits(key: string, parts?: EditsParts): EditsHolder {
  const holder: Holder = { snapshot: null };
  if (parts) partsOf.set(key, parts);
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
      else {
        stacks.delete(key);
        partsOf.delete(key);
      }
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

export function useEditsTarget(paramDesktopId: string | null | undefined, knownDesktopId: string | null, provider: string, sessionId: string): { desktopId: string | null; snapshot: EditsSnapshot | null } {
  const snapshot = useSyncExternalStore(
    subscribe,
    () => {
      const desktopId = resolveEditsDesktop(paramDesktopId, knownDesktopId, provider, sessionId);
      return desktopId === null ? null : getEditsSnapshot(editsKey(desktopId, provider, sessionId));
    },
    () => null,
  );
  return { desktopId: resolveEditsDesktop(paramDesktopId, knownDesktopId, provider, sessionId), snapshot };
}
