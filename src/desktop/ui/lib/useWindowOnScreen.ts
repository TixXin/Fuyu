import { useSyncExternalStore } from "react";
import { getDisplaysAwake, listenDisplaysAwake } from "./refresh-scheduler/api";
import { usePageHidden } from "./usePageHidden";

const listeners = new Set<() => void>();
let awake = true;
let stop: (() => void) | null = null;

function take(next: boolean) {
  if (next === awake) return;
  awake = next;
  for (const listener of [...listeners]) listener();
}

function watch(): () => void {
  let alive = true;
  let heard = false;
  let unlisten: (() => void) | null = null;
  void listenDisplaysAwake((next) => {
    heard = true;
    if (alive) take(next);
  })
    .then((off) => {
      if (!alive) return off();
      unlisten = off;
      return getDisplaysAwake().then((now) => {
        if (alive && !heard) take(now !== false);
      });
    })
    .catch(() => undefined);
  return () => {
    alive = false;
    unlisten?.();
  };
}

function subscribe(onChange: () => void): () => void {
  listeners.add(onChange);
  stop ??= watch();
  return () => {
    listeners.delete(onChange);
    if (listeners.size > 0) return;
    stop?.();
    stop = null;
    awake = true;
  };
}

export function useWindowOnScreen(): boolean {
  const displaysAwake = useSyncExternalStore(subscribe, () => awake, () => true);
  return !usePageHidden() && displaysAwake;
}
