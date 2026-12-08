import { createRunnerStore } from "../../plugin-kernel/runnerStore";
import type { CompactUsageReading } from "../compactBar";

export type CompactUsageSnapshot = {
  reading: CompactUsageReading;
  now: number;
  remaining: boolean;
  refresh: () => void;
};

export const compactUsageState = createRunnerStore<CompactUsageSnapshot | null>(null);
