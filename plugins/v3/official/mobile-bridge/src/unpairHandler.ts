import type { Handler } from "../../../../../packages/mobile-client/src/index.mjs";
import type { PushNotifier } from "./pushNotifier.ts";

export function unpairHandlers(
  notifier: Pick<PushNotifier, "forget">,
  onUnpaired?: () => unknown,
  onForgetDevice?: (deviceId: string) => unknown,
): Record<string, Handler> {
  return {
    "device.unpair": (_params, { deviceId, session, gateway, afterReply }) => {
      session.closing = true;
      const device = gateway.listDevices().find((item) => item.id === deviceId);
      void notifier.forget(device);
      void onForgetDevice?.(deviceId);
      afterReply(async () => {
        if (gateway.revokeSelf(session)) await onUnpaired?.();
      });
      return { unpaired: true };
    },
  };
}
