import type { Json, ServiceDefinition } from "../define.mjs";

export type ApprovalKind = "permission" | "question";
export type ApprovalDecision = "allow" | "deny";
export type ApprovalGrantLevel = "deny-only" | "allow-and-deny";
export type ApprovalCloseReason = "decided" | "timeout" | "disconnected" | "handedBack" | "shutdown" | "answeredElsewhere";

export type ApprovalDecidedBy =
  | { kind: "user" }
  | { kind: "plugin"; pluginId: string; displayName: string };

export type ApprovalItem = {
  id: number;
  kind: ApprovalKind;
  agent: string;
  sessionId: string;
  cwd: string | null;
  toolName: string;
  toolInput: Json;
  receivedAt: number;
  remoteHost?: string;
  canDecide: boolean;
};

export type ApprovalList = {
  approvals: ApprovalItem[];
  at: number;
};

export type ApprovalDecideParams = {
  id: number;
  decision: ApprovalDecision;
  message?: string;
};

export type ApprovalDecideResult = {
  accepted: true;
  id: number;
  decision: ApprovalDecision;
};

export type ApprovalSubmitParams = {
  agent: "antigravity";
  sessionId: string;
  cwd?: string;
  toolName: string;
  toolInput: Json;
};

export type ApprovalSubmitResult = {
  id: number;
  decision: ApprovalDecision | "ask";
  reason: ApprovalCloseReason;
  message?: string;
};

export type ApprovalPermissionStatus = {
  readDeclared: boolean;
  decideDeclared: boolean;
  decideGrant: "none" | ApprovalGrantLevel;
};

export type ApprovalAttendParams = {
  attending: boolean;
};

export type ApprovalAttendResult = {
  attending: boolean;
};

export type ApprovalsMethods = {
  list(): ApprovalList;
  decide(params: ApprovalDecideParams): ApprovalDecideResult;
  permission(): ApprovalPermissionStatus;
  /**
   * @since 0.3.18-beta.1 Says whether someone can answer approvals through this plugin right now, for example while a paired phone is connected.
   * With the island closed, approvals only wait for an answer while a plugin with the "allow and deny" grant says so; otherwise they go back to the terminal at once.
   * Say `false` as soon as nobody can answer. Stopping the plugin counts as `false`.
   */
  attend(params: ApprovalAttendParams): ApprovalAttendResult;
  /** @since 0.3.17-beta.4 */
  submit(params: ApprovalSubmitParams): ApprovalSubmitResult;
};

export type ApprovalsEvents = {
  arrived: { approval: ApprovalItem; at: number };
  closed: {
    id: number;
    reason: ApprovalCloseReason;
    decision?: ApprovalDecision;
    decidedBy?: ApprovalDecidedBy;
    at: number;
  };
};

/** @since 0.3.17-beta.1 */
export const approvalsV1: ServiceDefinition<ApprovalsMethods, ApprovalsEvents, {}>;
