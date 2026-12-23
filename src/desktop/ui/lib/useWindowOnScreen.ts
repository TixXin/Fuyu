import { useSyncExternalStore } from "react";
import { getDisplaysAwake, listenAppSwitch, listenDisplaysAwake } from "./refresh-scheduler/api";
import { usePageHidden } from "./usePageHidden";

const listeners = new Set<() => void>();
let users = 0;
let awake = true;
let stop: (() => void) | null = null;

const MOVE_GAP_MS = 500;
const NUDGES = ["pointermove", "pointerdown", "keydown", "focus"] as const;

function take(next: boolean) {
  if (next === awake) return;
  awake = next;
  for (const listener of [...listeners]) listener();
}

function askWhileAsleep(): () => void {
  let asking = false;
  let askedAt = -MOVE_GAP_MS;
  let unlisten: (() => void) | null = null;
  let over = false;
  const ask = (event?: Event) => {
    if (asking || over) return;
    if (event?.type === "pointermove" && performance.now() - askedAt < MOVE_GAP_MS) return;
    asking = true;
    askedAt = performance.now();
    void getDisplaysAwake()
      .then((now) => {
        if (now === true && !over) take(true);
      })
      .catch(() => undefined)
      .finally(() => (asking = false));
  };
  for (const name of NUDGES) window.addEventListener(name, ask, { passive: true });
  document.addEventListener("visibilitychange", ask);
  void listenAppSwitch(() => ask())
    .then((off) => (over ? off() : (unlisten = off)))
    .catch(() => undefined);
  return () => {
    over = true;
    for (const name of NUDGES) window.removeEventListener(name, ask);
    document.removeEventListener("visibilitychange", ask);
    unlisten?.();
  };
}

function watch(): () => void {
  let alive = true;
  let heard = false;
  let unlisten: (() => void) | null = null;
  let stopAsking: (() => void) | null = null;
  const follow = () => {
    if (awake) {
      stopAsking?.();
      stopAsking = null;
    } else stopAsking ??= askWhileAsleep();
  };
  listeners.add(follow);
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
    listeners.delete(follow);
    stopAsking?.();
    unlisten?.();
  };
}

function subscribe(onChange: () => void): () => void {
  listeners.add(onChange);
  users += 1;
  stop ??= watch();
  return () => {
    listeners.delete(onChange);
    users -= 1;
    if (users > 0) return;
    stop?.();
    stop = null;
    awake = true;
  };
}

export function useWindowOnScreen(): boolean {
  const displaysAwake = useSyncExternalStore(subscribe, () => awake, () => true);
  return !usePageHidden() && displaysAwake;
}
