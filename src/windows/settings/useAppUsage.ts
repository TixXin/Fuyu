import { useEffect, useState } from "react";
import { getAppUsage } from "./api";
import { summarizeUsage, type UsageSample, type UsageSummary } from "./appUsage";

const INTERVAL_MS = 2_000;

export function useAppUsage(intervalMs = INTERVAL_MS) {
  const [summary, setSummary] = useState<UsageSummary | null>(null);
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
          setSummary(summarizeUsage(previous, sample));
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

  return { summary, failed };
}
