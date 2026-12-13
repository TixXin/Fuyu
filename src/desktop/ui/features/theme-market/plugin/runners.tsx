import { useEffect } from "react";
import { appearanceV1 } from "@fuyu/plugin-services";
import type { AppearanceMode, IslandForm, JellyfishStyle, ThemeMode } from "../../../lib/settings/types";
import { activeTone } from "../../../lib/theme/themeMode";
import { useSystemDark } from "../../../lib/theme/useResolvedTheme";
import { windowServices } from "../../plugin-kernel/services";
import { defineSlot } from "../../plugin-kernel/slots";
import { OWNER } from "./owner.ts";

export const REPORT_RETRY_MS = 5_000;
export const REPORT_TRIES = 24;

type RunnerProps = {
  accent?: string | null;
  settings: {
    jellyfishStyle: JellyfishStyle;
    themeMode: ThemeMode;
    appearanceMode: AppearanceMode;
    islandForm: IslandForm;
    accentMode?: string;
    accentColor?: string;
  };
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");
const appearance = windowServices.get(appearanceV1);

function AppearanceRunner({ accent, settings }: RunnerProps) {
  const systemDark = useSystemDark();
  const jellyfishStyle = settings.jellyfishStyle;
  const themeMode = settings.themeMode;
  const resolvedTheme = activeTone(themeMode, systemDark);
  const appearanceMode = settings.appearanceMode;
  const islandForm = settings.islandForm;
  const accentColor = accent ?? (settings.accentMode === "pick" && settings.accentColor ? settings.accentColor : null);

  useEffect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const send = (left: number) => {
      appearance
        .report({
          jellyfishStyle,
          themeMode,
          resolvedTheme,
          accentColor,
          appearanceMode,
          islandForm,
        })
        .catch(() => {
          if (!stopped && left > 1) timer = setTimeout(() => send(left - 1), REPORT_RETRY_MS);
        });
    };
    send(REPORT_TRIES);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [jellyfishStyle, themeMode, resolvedTheme, accentColor, appearanceMode, islandForm]);
  return null;
}

runnerSlot.add({ id: "theme-market.appearance", component: AppearanceRunner }, OWNER);
