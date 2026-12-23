import { useCallback, useEffect, useRef, useState } from "react";
import type { ActionRunParams, ActionRunResult } from "@fuyu/plugin-services";
import { actionsClient } from "./useActionList.ts";

export type TrialState =
  | { phase: "idle" }
  | { phase: "running"; runId: string; step: number }
  | { phase: "finished"; result: ActionRunResult }
  | { phase: "error"; failure: unknown };

type TrialExtra = Pick<ActionRunParams, "params" | "confirmed" | "content">;

let counter = 0;
const nextRunId = () => `settings-${Date.now().toString(36)}-${(counter += 1)}`;

export function useActionTrial(actionId: string) {
  const [state, setState] = useState<TrialState>({ phase: "idle" });
  const current = useRef<string | null>(null);
  const live = useRef(true);

  useEffect(() => {
    live.current = true;
    const off = actionsClient.on("run", (event) => {
      if (event.runId !== current.current || event.state !== "running" || typeof event.step !== "number") return;
      const step = event.top ?? event.step;
      setState((now) => (now.phase === "running" && now.runId === event.runId ? { ...now, step } : now));
    });
    return () => {
      live.current = false;
      const runId = current.current;
      if (runId) void actionsClient.cancel({ runId }).catch(() => undefined);
      void off();
    };
  }, []);

  const run = useCallback(
    (input: string, extra: TrialExtra = {}) => {
      const runId = nextRunId();
      current.current = runId;
      setState({ phase: "running", runId, step: 0 });
      actionsClient
        .run({ id: actionId, input, surface: "settings", runId, trace: true, ...extra })
        .then((result) => {
          if (!live.current || current.current !== runId) return;
          current.current = null;
          setState({ phase: "finished", result });
        })
        .catch((failure: unknown) => {
          if (!live.current || current.current !== runId) return;
          current.current = null;
          setState({ phase: "error", failure });
        });
    },
    [actionId],
  );

  const cancel = useCallback(() => {
    const runId = current.current;
    if (runId) void actionsClient.cancel({ runId }).catch(() => undefined);
  }, []);

  const reset = useCallback(() => {
    if (current.current) return;
    setState({ phase: "idle" });
  }, []);

  return { state, run, cancel, reset };
}
