import { useEffect, useState } from "react";
import { getAppUsage } from "./api";
import { coreUsage, pushHistory, summarizeUsage, type UsageSample, type UsageSummary } from "./appUsage";

const INTERVAL_MS = 2_000;
export const HISTORY_POINTS = 60;

export function useAppUsage(intervalMs = INTERVAL_MS) {
  const [summary, setSummary] = useState<UsageSummary | null>(null);
  const [trace, setTrace] = useState<{ values: number[]; count: number }>({ values: [], count: 0 });
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let previous: UsageSample | null = null;
    let cancelled = false;
    let timer = 0;
    const read = async () => {
      if (document.visibilityState !== "hidden") {
        try {
          const processes = (await getAppUsage()) ?? [];
          if (cancelled) return;
          const sample: UsageSample = { at: performance.now(), processes };
          const next = summarizeUsage(previous, sample);
          const core = coreUsage(next);
          setSummary(next);
          if (core) setTrace((current) => ({ values: pushHistory(current.values, core.memoryBytes, HISTORY_POINTS), count: current.count + 1 }));
          setFailed(processes.length === 0);
          previous = sample;
        } catch (error) {
          if (cancelled) return;
          console.error("Failed to read Fuyu's own usage", error);
          setFailed(true);
        }
      } else {
        previous = null;
      }
      if (!cancelled) timer = window.setTimeout(() => void read(), intervalMs);
    };
    void read();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [intervalMs]);

  return { summary, history: trace.values, samples: trace.count, failed };
}
