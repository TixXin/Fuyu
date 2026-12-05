import { useEffect, useState } from "react";
import type { MarketInstallProgress } from "@fuyu/plugin-services";
import { marketClient } from "./pluginMarketActions";

export function useInstallProgress(name: string | null, active: boolean): MarketInstallProgress | null {
  const [progress, setProgress] = useState<MarketInstallProgress | null>(null);
  useEffect(() => {
    if (!active) return;
    let live = true;
    const off = marketClient.on("installProgress", (event) => {
      if (live && (name === null || event.name === name)) setProgress(event);
    });
    return () => {
      live = false;
      setProgress(null);
      void off();
    };
  }, [active, name]);
  return active ? progress : null;
}
