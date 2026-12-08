import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useState } from "react";
import { EMPTY_SNAPSHOT, METHODS, TOPICS, type HealthSnapshot } from "./model.ts";

const errorText = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export function useHealth(ctx: Context) {
  const [snapshot, setSnapshot] = useState<HealthSnapshot>(EMPTY_SNAPSHOT);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const take = (next: HealthSnapshot) => setSnapshot((prev) => (next.at >= prev.at ? next : prev));
    const off = ctx.host.on(TOPICS.snapshot, take);
    ctx.host.call<HealthSnapshot>(METHODS.snapshot).then(take, (reason: unknown) => setError(errorText(reason)));
    return () => {
      void off();
    };
  }, [ctx]);

  const invoke = useCallback(
    (method: string, params?: unknown) => {
      setError(null);
      ctx.host
        .call<HealthSnapshot>(method, params)
        .then((next) => setSnapshot((prev) => (next.at >= prev.at ? next : prev)))
        .catch((reason: unknown) => setError(errorText(reason)));
    },
    [ctx],
  );

  return { snapshot, error, invoke };
}
