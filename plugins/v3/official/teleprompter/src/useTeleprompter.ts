import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useState } from "react";
import { DEFAULT_SETTINGS, METHODS, TOPICS, type TeleprompterSnapshot } from "./model.ts";

const EMPTY: TeleprompterSnapshot = {
  scripts: [],
  settings: DEFAULT_SETTINGS,
  playback: { activeId: null, playing: false, progress: 0, revision: 0 },
  at: 0,
};

const errorText = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export function useTeleprompter(ctx: Context) {
  const [state, setState] = useState<TeleprompterSnapshot>(EMPTY);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const take = (next: TeleprompterSnapshot) => setState((prev) => (next.at >= prev.at ? next : prev));
    const off = ctx.host.on(TOPICS.snapshot, take);
    ctx.host.call<TeleprompterSnapshot>(METHODS.snapshot).then(take, (reason: unknown) => setError(errorText(reason)));
    return () => {
      void off();
    };
  }, [ctx]);

  const invoke = useCallback(
    async (method: string, params?: unknown): Promise<boolean> => {
      setError(null);
      try {
        const next = await ctx.host.call<TeleprompterSnapshot>(method, params);
        setState((prev) => (next.at >= prev.at ? next : prev));
        return true;
      } catch (reason) {
        setError(errorText(reason));
        return false;
      }
    },
    [ctx],
  );

  const invokeQuiet = useCallback(
    (method: string, params?: unknown) => {
      ctx.host.call<TeleprompterSnapshot>(method, params).catch(() => {});
    },
    [ctx],
  );

  return { state, error, setError, invoke, invokeQuiet };
}
