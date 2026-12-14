import type { Handler } from "../../../../../packages/mobile-client/src/index.mjs";
import type { PushNotifier } from "./pushNotifier.ts";

export function unpairHandlers(notifier: Pick<PushNotifier, "forget">, onUnpaired?: () => unknown): Record<string, Handler> {
  return {
    "device.unpair": (_params, { deviceId, session, gateway, afterReply }) => {
      session.closing = true;
      const device = gateway.listDevices().find((item) => item.id === deviceId);
      void notifier.forget(device);
      afterReply(async () => {
        if (gateway.revokeSelf(session)) await onUnpaired?.();
      });
      return { unpaired: true };
    },
  };
}
