import type { failureReasonZh } from "./failureReasonZh.ts";

export const failureReasonEn: Record<keyof typeof failureReasonZh, string> = {
  failureSummaryQuota: "Quota reached. Wait for reset to continue.",
  failureSummaryRateLimit: "Rate limited. Try again shortly.",
  failureSummaryNetwork: "Connection interrupted. Check network and retry.",
  failureSummaryStopped: "Stopped manually.",
  failureSummaryOther: "Run failed. Expand for original details.",
  failureDetailShow: "Details",
  failureDetailHide: "Hide details",
};
