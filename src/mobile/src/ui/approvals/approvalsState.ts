export type ApprovalComputerInput = {
  id: string;
  state: "idle" | "connecting" | "online" | "offline";
};

export type ApprovalsViewState =
  | { kind: "ready"; banner: null | { type: "partial-error" | "partial-offline"; count: number } }
  | { kind: "empty" }
  | { kind: "empty-partial-offline"; offlineCount: number }
  | { kind: "offline"; connecting: boolean }
  | { kind: "loading" }
  | { kind: "error"; timedOut: boolean }
  | { kind: "outdated" };

const OUTDATED_CODES = new Set(["UNKNOWN_METHOD", "METHOD_NOT_FOUND", "NOT_DECLARED"]);

export function isOutdatedApprovalError(code: string | undefined | null): boolean {
  return Boolean(code && OUTDATED_CODES.has(code));
}

export function resolveApprovalsState(input: {
  computers: readonly ApprovalComputerInput[];
  approvalsCount: number;
  byDesktop: Record<string, unknown>;
  failed: Record<string, string>;
  timedOut: Record<string, boolean>;
}): ApprovalsViewState {
  const { computers, approvalsCount, byDesktop, failed, timedOut } = input;
  if (computers.length === 0) return { kind: "empty" };
  const onlineIds = computers.filter((item) => item.state === "online").map((item) => item.id);
  const offlineCount = computers.length - onlineIds.length;
  const connecting = computers.some((item) => item.state === "connecting");
  if (onlineIds.length === 0) return { kind: "offline", connecting };

  const outdatedIds = onlineIds.filter((id) => isOutdatedApprovalError(failed[id]));
  const failedIds = onlineIds.filter((id) => Boolean(failed[id]) && !isOutdatedApprovalError(failed[id]));
  const timedOutIds = onlineIds.filter((id) => Boolean(timedOut[id]));
  const errorCount = new Set([...failedIds, ...timedOutIds]).size;

  if (approvalsCount > 0) {
    if (errorCount > 0) return { kind: "ready", banner: { type: "partial-error", count: errorCount } };
    if (offlineCount > 0) return { kind: "ready", banner: { type: "partial-offline", count: offlineCount } };
    return { kind: "ready", banner: null };
  }

  if (outdatedIds.length > 0) return { kind: "outdated" };
  if (errorCount > 0) return { kind: "error", timedOut: failedIds.length === 0 && timedOutIds.length > 0 };
  const pendingLoad = onlineIds.some((id) => !(id in byDesktop));
  if (pendingLoad) return { kind: "loading" };
  if (offlineCount > 0) return { kind: "empty-partial-offline", offlineCount };
  return { kind: "empty" };
}
