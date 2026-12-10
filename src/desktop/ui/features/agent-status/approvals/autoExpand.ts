import type { AgentApprovalRequest } from "./api";

export type ApprovalAutoExpandPolicy = {
  approval: boolean;
  question: boolean;
};

export function shouldAutoExpandRequest(
  request: Pick<AgentApprovalRequest, "kind"> | null | undefined,
  policy: ApprovalAutoExpandPolicy,
): boolean {
  if (!request) return false;
  return request.kind === "question" ? policy.question : policy.approval;
}

export function pickActiveApprovalRequest<T extends Pick<AgentApprovalRequest, "kind">>(
  pending: readonly T[],
  policy: ApprovalAutoExpandPolicy,
  isOpenOnAgents: boolean,
): T | null {
  if (pending.length === 0) return null;
  if (isOpenOnAgents || shouldAutoExpandRequest(pending[0], policy)) return pending[0];
  return pending.find((item) => shouldAutoExpandRequest(item, policy)) ?? pending[0];
}
