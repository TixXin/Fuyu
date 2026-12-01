import { isTauri } from "@tauri-apps/api/core";
import { useEffect, useLayoutEffect, useRef } from "react";
import { useTranslation } from "../../../i18n";
import { islandNoticesV1 } from "../../../lib/island-notices/service";
import { windowServices } from "../../plugin-kernel/services";
import { defineSlot } from "../../plugin-kernel/slots";
import { listenAppNoticeArrived, openNoticeApp } from "../api";
import { appIdOfAction, islandNoticeOf } from "../appNotices.ts";
import { OWNER } from "./owner.ts";

const runnerSlot = defineSlot<object>("island.runner/v1");
const notices = windowServices.get(islandNoticesV1);

function AppNoticesRunner() {
  const openLabel = useTranslation().messages.appNotices.open;
  const label = useRef(openLabel);
  useLayoutEffect(() => {
    label.current = openLabel;
  }, [openLabel]);

  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listenAppNoticeArrived((notice) => {
      void notices.notify(islandNoticeOf(notice, OWNER, label.current)).catch((error: unknown) => console.error("Could not show an app notification", error));
    }).then((off) => {
      if (disposed) off();
      else unlisten = off;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    const off = notices.on("action", ({ pluginId, action }) => {
      if (pluginId !== OWNER) return;
      const appId = appIdOfAction(action);
      if (appId) void openNoticeApp(appId).catch((error: unknown) => console.error("Could not open the app of a notification", error));
    });
    return () => void off();
  }, []);

  return null;
}

runnerSlot.add({ id: "app-notices.runner", component: AppNoticesRunner }, OWNER);
