import type { Handler } from "../../../../../packages/mobile-client/src/index.mjs";
import { bool, ParamError } from "./model.ts";
import { FOREGROUND, type PushNotifier } from "./pushNotifier.ts";
import { readRegisterParams } from "./pushRecord.ts";

export function pushHandlers(notifier: PushNotifier): Record<string, Handler> {
  return {
    "push.register": (params, { deviceId }) => notifier.register(deviceId, readRegisterParams(params)),
    "push.unregister": (_params, { deviceId }) => notifier.unregister(deviceId),
    "push.status": (_params, { deviceId }) => notifier.status(deviceId),
    "push.presence": (params, { session }) => {
      const foreground = bool(params, "foreground");
      if (foreground === undefined) throw new ParamError("foreground must be true or false");
      session.data.set(FOREGROUND, foreground);
      if (!foreground) void notifier.backfill();
      return { foreground };
    },
  };
}
