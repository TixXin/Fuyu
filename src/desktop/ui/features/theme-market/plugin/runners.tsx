import { useEffect } from "react";
import { appearanceV1 } from "@fuyu/plugin-services";
import type { JellyfishStyle } from "../../../lib/settings/types";
import { windowServices } from "../../plugin-kernel/services";
import { defineSlot } from "../../plugin-kernel/slots";
import { OWNER } from "./owner.ts";

export const REPORT_RETRY_MS = 5_000;
export const REPORT_TRIES = 24;

type RunnerProps = { settings: { jellyfishStyle: JellyfishStyle } };

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");
const appearance = windowServices.get(appearanceV1);

function AppearanceRunner({ settings }: RunnerProps) {
  const jellyfishStyle = settings.jellyfishStyle;
  useEffect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const send = (left: number) => {
      appearance.report({ jellyfishStyle }).catch(() => {
        if (!stopped && left > 1) timer = setTimeout(() => send(left - 1), REPORT_RETRY_MS);
      });
    };
    send(REPORT_TRIES);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [jellyfishStyle]);
  return null;
}

runnerSlot.add({ id: "theme-market.appearance", component: AppearanceRunner }, OWNER);
