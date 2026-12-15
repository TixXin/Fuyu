import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useState } from "react";
import { DEFAULT_SETTINGS, METHODS, TOPICS, type OffWorkSnapshot } from "./model.ts";

const EMPTY: OffWorkSnapshot = {
  settings: DEFAULT_SETTINGS,
  holidays: {},
  holidaySync: { status: "idle", years: [], source: null, updatedAt: null, error: null },
  at: 0,
};

const errorText = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export function useOffWork(ctx: Context) {
  const [state, setState] = useState<OffWorkSnapshot>(EMPTY);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let pushed = false;
    const off = ctx.host.on(TOPICS.snapshot, (next: OffWorkSnapshot) => {
      pushed = true;
      setState(next);
    });
    ctx.host.call<OffWorkSnapshot>(METHODS.snapshot).then(
      (next) => {
        if (!pushed) setState(next);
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
        .call<OffWorkSnapshot>(method, params)
        .then((next) => setState(next))
        .catch((reason: unknown) => setError(errorText(reason)));
    },
    [ctx],
  );

  return { state, error, invoke };
}

export function useNow(fast: boolean, active = true): number {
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
    const arm = (current: number) => {
      const step = fast ? 1_000 : 15_000;
      const delay = fast ? 1_000 - (current % 1_000) + 20 : step - (current % step) + 50;
      // eslint-disable-next-line fuyu/no-unmanaged-timer -- window part has no ctx timers; the effect cleanup clears it
      timer = setTimeout(tick, delay);
    };
    const tick = () => {
      timer = null;
      if (typeof document !== "undefined" && document.visibilityState === "hidden") return;
      const current = Date.now();
      setNow(current);
      arm(current);
    };
    const onVisibility = () => {
      stop();
      if (typeof document === "undefined" || document.visibilityState !== "hidden") {
        const current = Date.now();
        setNow(current);
        arm(current);
      }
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
  }, [fast, active]);
  return now;
}
