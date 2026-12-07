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
    const take = (next: OffWorkSnapshot) => setState((prev) => (next.at >= prev.at ? next : prev));
    const off = ctx.host.on(TOPICS.snapshot, take);
    ctx.host.call<OffWorkSnapshot>(METHODS.snapshot).then(take, (reason: unknown) => setError(errorText(reason)));
    return () => {
      void off();
    };
  }, [ctx]);

  const invoke = useCallback(
    (method: string, params?: unknown) => {
      setError(null);
      ctx.host
        .call<OffWorkSnapshot>(method, params)
        .then((next) => setState((prev) => (next.at >= prev.at ? next : prev)))
        .catch((reason: unknown) => setError(errorText(reason)));
    },
    [ctx],
  );

  return { state, error, invoke };
}

export function useNow(fast: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const tick = () => {
      const current = Date.now();
      setNow(current);
      const step = fast ? 1_000 : 15_000;
      const delay = fast ? 1_000 - (current % 1_000) + 20 : step - (current % step) + 50;
      // eslint-disable-next-line fuyu/no-unmanaged-timer -- window part has no ctx timers; the effect cleanup clears it
      timer = setTimeout(tick, delay);
    };
    const initial = Date.now();
    const step = fast ? 1_000 : 15_000;
    const delay = fast ? 1_000 - (initial % 1_000) + 20 : step - (initial % step) + 50;
    // eslint-disable-next-line fuyu/no-unmanaged-timer -- window part has no ctx timers; the effect cleanup clears it
    timer = setTimeout(tick, delay);
    return () => clearTimeout(timer);
  }, [fast]);
  return now;
}
