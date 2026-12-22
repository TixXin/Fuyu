import { AppState } from "react-native";
import { readPairedList } from "../core/pairStore.ts";
import { resyncPushKeys } from "../core/pushKeys.ts";
import { connection } from "../core/connection.ts";
import { en } from "../i18n/en.ts";
import { fill } from "../i18n/format.ts";
import { zh } from "../i18n/zh.ts";
import { createPushController, type LocalText } from "./controller.ts";
import { setActiveViewingProvider } from "./foregroundPolicy.ts";
import { nativeKeepAlive } from "./keepAlive.ts";
import { liveActivityManager, readLiveSupport } from "./liveActivity.ts";
import { prefsStore } from "./prefs.ts";
import { nativeSystem } from "./system";

const localText: LocalText = (language, computer, item) => {
  const table = language === "zh" ? zh : en;
  return {
    title: fill(table.pushLocalTitle, { computer: computer || table.pushTitle }),
    body: item.toolName ? fill(table.pushLocalBodyTool, { tool: item.toolName }) : table.pushLocalBody,
  };
};

export const pushController = createPushController({
  connection: {
    subscribe: connection.subscribe,
    computers: () => (connection.snapshot().demo ? [] : connection.snapshot().computers).map((item) => ({ id: item.id, state: item.state, epoch: item.epoch, name: item.paired.desktop.name ?? "" })),
    rpcFor: (id) => (connection.snapshot().demo ? null : connection.rpcFor(id)),
    isDemo: () => connection.snapshot().demo,
  },
  system: nativeSystem,
  prefs: prefsStore,
  keepAlive: nativeKeepAlive,
  app: {
    state: () => AppState.currentState ?? "active",
    subscribe: (listener) => {
      const subscription = AppState.addEventListener("change", listener);
      return () => subscription.remove();
    },
  },
  now: () => Date.now(),
  schedule: (run, ms) => {
    const timer = setTimeout(run, ms);
    return () => clearTimeout(timer);
  },
  localText,
  liveSupported: () => readLiveSupport().supported,
  applyHideBody: () => resyncPushKeys(readPairedList),
  onDismissAll: () => liveActivityManager.onNotificationsCleared(),
});

setActiveViewingProvider(() => pushController.currentViewing());
