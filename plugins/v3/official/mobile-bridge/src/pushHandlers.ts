import type { Handler } from "../../../../../packages/mobile-client/src/index.mjs";
import { bool, ParamError } from "./model.ts";
import { FOREGROUND, VIEWING, type PushNotifier } from "./pushNotifier.ts";
import { readViewing } from "./pushPrefs.ts";
import { readLiveTokenParams, readRegisterParams, readSetPrefsParams } from "./pushRecord.ts";

export function pushHandlers(notifier: PushNotifier): Record<string, Handler> {
  return {
    "push.register": (params, { deviceId }) => notifier.register(deviceId, readRegisterParams(params)),
    "push.setPrefs": (params, { deviceId }) => notifier.setPrefs(deviceId, readSetPrefsParams(params)),
    "push.liveToken": (params, { deviceId }) => notifier.setLiveToken(deviceId, readLiveTokenParams(params)),
    "push.liveOrder": () => notifier.nextLiveOrder(),
    "push.unregister": (_params, { deviceId }) => notifier.unregister(deviceId),
    "push.status": (_params, { deviceId }) => notifier.status(deviceId),
    "push.presence": (params, { session }) => {
      const foreground = bool(params, "foreground");
      if (foreground === undefined) throw new ParamError("foreground must be true or false");
      const viewing = readViewing(params.viewing);
      session.data.set(FOREGROUND, foreground);
      if (!foreground) {
        session.data.delete(VIEWING);
      } else if (viewing === null) {
        session.data.delete(VIEWING);
      } else if (viewing !== undefined) {
        session.data.set(VIEWING, viewing);
      }
      notifier.liveResync();
      if (!foreground || viewing !== undefined) void notifier.backfill();
      return viewing === undefined ? { foreground } : { foreground, viewing: foreground ? viewing : null };
    },
  };
}
