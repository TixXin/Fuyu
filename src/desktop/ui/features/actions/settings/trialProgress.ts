import type { ActionTraceStep } from "@fuyu/plugin-services";

export type TrialRow = { status: "ok" | "failed" | "running" | "waiting"; ran: boolean; ms: number; output: string | null };

export function rowsWhileRunning(count: number, current: number): TrialRow[] {
  return Array.from({ length: count }, (_, index) => {
    const number = index + 1;
    return { status: number < current ? "ok" : number === current ? "running" : "waiting", ran: false, ms: 0, output: null };
  });
}

export function rowsOfTrace(count: number, trace: readonly ActionTraceStep[]): TrialRow[] {
  return Array.from({ length: count }, (_, index) => {
    const own = trace.filter((item) => item.top === index + 1);
    if (own.length === 0) return { status: "waiting", ran: false, ms: 0, output: null };
    return {
      status: own.every((item) => item.ok) ? "ok" : "failed",
      ran: true,
      ms: own.reduce((sum, item) => sum + item.ms, 0),
      output: own.reduce<string | null>((last, item) => item.output ?? last, null),
    };
  });
}

export const topOf = (step: number, trace: readonly ActionTraceStep[]) => trace.find((item) => item.step === step)?.top ?? step;
