import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useState } from "react";
import { EMPTY_SNAPSHOT, METHODS, TOPICS, type HealthSnapshot } from "./model.ts";

const errorText = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export function useHealth(ctx: Context) {
  const [snapshot, setSnapshot] = useState<HealthSnapshot>(EMPTY_SNAPSHOT);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let pushed = false;
    const off = ctx.host.on(TOPICS.snapshot, (next: HealthSnapshot) => {
      pushed = true;
      setSnapshot(next);
    });
    ctx.host.call<HealthSnapshot>(METHODS.snapshot).then(
      (next) => {
        if (!pushed) setSnapshot(next);
      },
      (reason: unknown) => setError(errorText(reason)),
    );
    return () => {
      void off();
    };
  }, [ctx]);

  const invoke = useCallback(
    (method: string, params?: unknown) => {
      setError(null);
      ctx.host
        .call<HealthSnapshot>(method, params)
        .then((next) => setSnapshot(next))
        .catch((reason: unknown) => setError(errorText(reason)));
    },
    [ctx],
  );

  return { snapshot, error, invoke };
}

export function useNow(active: boolean, fallback: number): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const stop = () => {
      if (timer !== null) {
        clearTimeout(timer);
        timer = null;
      }
    };
    const tick = () => {
      timer = null;
      if (typeof document !== "undefined" && document.visibilityState === "hidden") return;
      const at = Date.now();
      setNow(at);
      // eslint-disable-next-line fuyu/no-unmanaged-timer -- window part has no ctx timers; the effect cleanup clears it
      timer = setTimeout(tick, 1000 - (at % 1000) + 5);
    };
    const onVisibility = () => {
      stop();
      if (typeof document === "undefined" || document.visibilityState !== "hidden") tick();
    };
    onVisibility();
    if (typeof document !== "undefined") {
      // eslint-disable-next-line fuyu/no-unmanaged-listener -- window visibility listener is removed in the effect cleanup
      document.addEventListener("visibilitychange", onVisibility);
    }
    return () => {
      stop();
      if (typeof document !== "undefined") document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [active]);
  return active ? now : fallback;
}
