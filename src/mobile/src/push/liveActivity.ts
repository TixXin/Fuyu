import { AppState, Platform } from "react-native";
import { connection } from "../core/connection.ts";
import { fuyuPush, type LiveSupportInfo } from "../core/pushNative.ts";
import {
  createLiveActivityController,
  PREVIEW_DESKTOP_ID,
  readLiveSupportFrom,
} from "./liveActivityController.ts";
import { createLivePreview } from "./livePreview.ts";
import { prefsStore } from "./prefs.ts";

export { PREVIEW_DESKTOP_ID };

export function readLiveSupport(): LiveSupportInfo {
  return readLiveSupportFrom(fuyuPush);
}

const platform = Platform.OS === "ios" ? "ios" : Platform.OS === "android" ? "android" : "web";

const schedule = (run: () => void, ms: number) => {
  const timer = setTimeout(run, ms);
  return () => clearTimeout(timer);
};

const core = createLiveActivityController({
  platform,
  now: () => Date.now(),
  schedule,
  appActive: () => (AppState.currentState ?? "active") === "active",
  subscribeApp: (listener) => {
    const sub = AppState.addEventListener("change", listener);
    return () => sub.remove();
  },
  isDev: typeof __DEV__ === "boolean" ? __DEV__ : false,
  connection,
  prefs: prefsStore,
  native: fuyuPush,
});

const preview = createLivePreview({ desktopId: PREVIEW_DESKTOP_ID, now: () => Date.now(), schedule, native: fuyuPush });

export const liveActivityManager = {
  ...core,
  ...preview,
};
