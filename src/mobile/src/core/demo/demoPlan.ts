import type { DemoBlock } from "./types.ts";

type Status = "pending" | "in_progress" | "completed";

export const DEMO_PLAN_CALL = "demo-search-plan";

export function demoPlanUse(steps: readonly (readonly [Status, string, string])[]): DemoBlock {
  const todos = steps.map(([status, content, activeForm]) => ({ content, activeForm, status }));
  return { kind: "toolUse", callId: DEMO_PLAN_CALL, name: "TodoWrite", input: JSON.stringify({ todos }) };
}

export function demoPlanResult(): DemoBlock {
  return { kind: "toolResult", callId: DEMO_PLAN_CALL, name: "TodoWrite", output: "ok", isError: false, truncated: false };
}
