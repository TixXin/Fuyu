import type { Handler } from "../../../../../packages/mobile-client/src/index.mjs";
import type { PushNotifier } from "./pushNotifier.ts";

export function unpairHandlers(notifier: Pick<PushNotifier, "forget">): Record<string, Handler> {
  return {
    "device.unpair": (_params, { deviceId, session, gateway, afterReply }) => {
      session.closing = true;
      const device = gateway.listDevices().find((item) => item.id === deviceId);
      void notifier.forget(device);
      afterReply(() => {
        gateway.revokeSelf(session);
      });
      return { unpaired: true };
    },
  };
}
