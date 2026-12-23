import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useState } from "react";
import { DEFAULT_SETTINGS, METHODS, TOPICS, type HistorySettings, type HistoryState } from "./model.ts";

const EMPTY: HistoryState = { settings: DEFAULT_SETTINGS, settingsLost: false, records: [], at: 0 };

const errorText = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export function useHistory(ctx: Context) {
  const [state, setState] = useState<HistoryState>(EMPTY);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    ctx.host.call<HistoryState>(METHODS.getState).then(
      (next) => {
        setState(next);
        setReady(true);
        setError(null);
      },
      (reason: unknown) => setError(errorText(reason)),
    );
  }, [ctx]);

  useEffect(() => {
    const off = ctx.host.on(TOPICS.changed, load);
    load();
    return () => {
      void off();
    };
  }, [ctx, load]);

  const patch = useCallback(
    (next: Partial<HistorySettings>) => {
      setError(null);
      ctx.host
        .call<HistoryState>(METHODS.setSettings, next)
        .then(setState)
        .catch((reason: unknown) => setError(errorText(reason)));
    },
    [ctx],
  );

  const focus = useCallback(
    (params: { provider: string; sessionId: string; cwd: string | null; title: string | null }) =>
      ctx.host.call<{ found: boolean }>(METHODS.focus, params),
    [ctx],
  );

  return { state, ready, error, load, patch, focus };
}
