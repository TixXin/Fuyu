import type { AgentApprovalRequest } from "./api";

export const PLAN_TOOL = "ExitPlanMode";

export const PLAN_REJECTED_MESSAGE = "The user did not approve this plan in Fuyu. Keep planning and ask what to change.";

export const PLAN_EXPANDED_LINES = 22;

export function isPlanRequest(request: Pick<AgentApprovalRequest, "agent" | "kind" | "toolName" | "ask">): boolean {
  return !request.ask && request.kind === "permission" && request.agent === "claudeCode" && request.toolName === PLAN_TOOL;
}

export function planText(toolInput: unknown): string {
  if (toolInput && typeof toolInput === "object" && !Array.isArray(toolInput)) {
    const plan = (toolInput as Record<string, unknown>).plan;
    if (typeof plan === "string") return plan.trim();
  }
  return "";
}

export function planFeedback(text: string): string {
  return text.trim() || PLAN_REJECTED_MESSAGE;
}
