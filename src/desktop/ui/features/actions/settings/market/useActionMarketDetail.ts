import { useCallback, useEffect, useRef, useState } from "react";
import { marketV1, type MarketActionDetails } from "@fuyu/plugin-services";
import { windowServices } from "../../../plugin-kernel/services";

export const actionMarketClient = windowServices.get(marketV1);

export type ActionMarketDetailState =
  | { phase: "loading"; details: MarketActionDetails | null }
  | { phase: "ready"; details: MarketActionDetails }
  | { phase: "failed"; details: MarketActionDetails | null; error: unknown };

export function useActionMarketDetail(id: string, onChanged?: () => void) {
  const [state, setState] = useState<ActionMarketDetailState>({ phase: "loading", details: null });
  const [busy, setBusy] = useState<"install" | "uninstall" | null>(null);
  const [failure, setFailure] = useState<unknown>(null);
  const [installed, setInstalled] = useState(false);
  const seq = useRef(0);
  const changedRef = useRef(onChanged);
  useEffect(() => {
    changedRef.current = onChanged;
  });

  const load = useCallback(
    async (version?: string) => {
      const mine = (seq.current += 1);
      setState((current) => ({ phase: "loading", details: current.details }));
      try {
        const details = await actionMarketClient.actionDetails(version ? { id, version } : { id });
        if (mine === seq.current) setState({ phase: "ready", details });
      } catch (error) {
        if (mine === seq.current) setState((current) => ({ phase: "failed", details: current.details, error }));
      }
    },
    [id],
  );

  useEffect(() => {
    void load();
  }, [load]);

  const run = async (kind: "install" | "uninstall", work: () => Promise<unknown>) => {
    setBusy(kind);
    setFailure(null);
    try {
      await work();
      setInstalled(kind === "install");
      changedRef.current?.();
      await load();
    } catch (error) {
      setFailure(error);
    } finally {
      setBusy(null);
    }
  };

  return {
    state,
    busy,
    failure,
    installed,
    reload: load,
    install: (version: string) => run("install", () => actionMarketClient.installAction({ id, version })),
    uninstall: () => run("uninstall", () => actionMarketClient.uninstallAction({ id })),
  };
}
