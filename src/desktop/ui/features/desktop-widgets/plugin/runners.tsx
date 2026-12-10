import { BUILTIN } from "@fuyu/plugin-base/client/slots";
import { defineSlot } from "../../plugin-kernel/slots";
import { useDesktopWidgetsSync } from "../useDesktopWidgetsSync";

const runnerSlot = defineSlot<Record<string, unknown>>("island.runner/v1");

function DesktopWidgetsRunner() {
  useDesktopWidgetsSync();
  return null;
}

runnerSlot.add({ id: "desktop-widgets.sync", component: DesktopWidgetsRunner }, BUILTIN);
