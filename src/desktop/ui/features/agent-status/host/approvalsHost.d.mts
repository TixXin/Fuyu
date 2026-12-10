import type { Context } from "@fuyu/plugin-base";
import type { ApprovalDecision, ApprovalSubmitResult, Json, ServiceErrorCode } from "@fuyu/plugin-services";

export function approvalsError(code: ServiceErrorCode, message: string, data?: unknown): Error & { code: ServiceErrorCode; data?: unknown };
export function fromApprovalRust(error: unknown): Error & { code: ServiceErrorCode; data: { reason: string; args?: Record<string, unknown>; detail?: string } };
export function normalizeDecideParams(params: unknown): { id: number; decision: ApprovalDecision; message: string | null };
export function normalizeSubmitParams(params: unknown): { agent: string; sessionId: string; cwd: string | null; toolName: string; toolInput: Json };
export function toSubmitResult(payload: unknown): ApprovalSubmitResult;
export function provideApprovalsService(ctx: Context): unknown;
