import { parseFailureReason, type SessionFailureReason } from "../../core/agentUsageExtra.ts";
import type { failureReasonZh } from "../../i18n/failureReasonZh.ts";

export type FailureSummaryKey = Exclude<keyof typeof failureReasonZh, "failureDetailShow" | "failureDetailHide">;

const SUMMARY_KEYS: Record<SessionFailureReason, FailureSummaryKey> = {
  quota: "failureSummaryQuota",
  rateLimit: "failureSummaryRateLimit",
  network: "failureSummaryNetwork",
  stopped: "failureSummaryStopped",
  other: "failureSummaryOther",
};

export function failureReasonSummaryKey(reason: string | null | undefined): FailureSummaryKey | null {
  const parsed = parseFailureReason(reason);
  return parsed ? SUMMARY_KEYS[parsed] : null;
}

export type SessionErrorDisplay = {
  summaryKey: FailureSummaryKey | null;
  rawText: string;
  detail: string | null;
};

export function resolveSessionErrorDisplay(
  rawMessage: string,
  failureReason: string | null | undefined,
): SessionErrorDisplay {
  const rawText = rawMessage.trim();
  const summaryKey = failureReasonSummaryKey(failureReason);
  if (!summaryKey) {
    return { summaryKey: null, rawText, detail: null };
  }
  return {
    summaryKey,
    rawText,
    detail: rawText || null,
  };
}
