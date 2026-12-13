import type { TextKey } from "../../i18n/zh.ts";
import type { RegStatus } from "../../push/registrar.ts";

export function statusKey(status: RegStatus | undefined, enabled: boolean): TextKey {
  if (!enabled || !status) return "pushStatusOff";
  switch (status.state) {
    case "registering":
      return "pushStatusRegistering";
    case "registered":
      return "pushStatusRegistered";
    case "offline":
      return "pushStatusOffline";
    case "no-gateway":
      return "pushStatusNoGateway";
    case "unsupported":
      return "pushStatusUnsupported";
    case "rejected":
      return "pushStatusRejected";
    case "failed":
      return "pushStatusFailed";
    default:
      return "pushStatusOff";
  }
}

export function canRetry(status: RegStatus | undefined): boolean {
  return status?.state === "failed";
}
