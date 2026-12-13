import type { Context } from "@fuyu/plugin-base";
import { islandSurfaceV1 } from "@fuyu/plugin-services";
import { formatMs, isTicking, remainingMs, type Phase, type PomodoroSnapshot } from "./model.ts";
import { text } from "./text.ts";

export interface PomodoroSurface {
  sync(snapshot: PomodoroSnapshot): void;
  celebrate(phase: Phase): void;
}

export function createPomodoroSurface(ctx: Context): PomodoroSurface {
  let surface: ReturnType<typeof ctx.services.get<typeof islandSurfaceV1>> | null = null;
  try {
    surface = ctx.services.get(islandSurfaceV1);
  } catch {
    surface = null;
  }

  let active = false;
  let lastLineKey = "";
  let lastProgressKey = "";
  let lastCardKey = "";

  const ignore = () => {};

  function sync(snapshot: PomodoroSnapshot) {
    if (!surface) return;
    const { phase, timer, at } = snapshot;
    if (!phase || !timer) {
      if (active) {
        active = false;
        lastLineKey = "";
        lastProgressKey = "";
        lastCardKey = "";
        void surface.clear({ kinds: ["line", "progress", "hoverCard"] }).catch(ignore);
      }
      return;
    }

    active = true;
    const running = isTicking(timer, at);
    const left = remainingMs(timer, at);
    const leftText = formatMs(left);
    const phaseLabel = text.phase[phase];
    const lineText = running
      ? `${phaseLabel} ${leftText}${snapshot.activeLabel ? ` · ${snapshot.activeLabel}` : ""}`
      : `${text.paused} ${leftText}`;
    const lineLevel = running ? "active" : "ambient";
    const lineKey = `${lineLevel}|${lineText}`;
    if (lineKey !== lastLineKey) {
      lastLineKey = lineKey;
      void surface.setLine({ text: lineText, level: lineLevel, command: "pause" }).catch(ignore);
    }

    if (running && timer.durationMs > 0) {
      const elapsed = Math.max(0, timer.durationMs - left);
      const startedAt = Math.max(0, at - elapsed);
      const progressKey = `${Math.round(startedAt / 1000)}|${timer.durationMs}|${phase}`;
      if (progressKey !== lastProgressKey) {
        lastProgressKey = progressKey;
        void surface.setProgress({ startedAt, durationMs: timer.durationMs, label: phaseLabel }).catch(ignore);
      }
    } else if (lastProgressKey !== "") {
      lastProgressKey = "";
      void surface.clear({ kinds: ["progress"] }).catch(ignore);
    }

    const title = snapshot.activeLabel || phaseLabel;
    const subtitle = `${running ? phaseLabel : text.paused} · ${leftText}`;
    const badge = text.today(snapshot.rounds, snapshot.settings.dailyGoal);
    const actionLabel = running ? text.pause : text.resume;
    const actionIcon = running ? "pause" : "play";
    const cardKey = `${title}|${subtitle}|${badge}|${actionIcon}`;
    if (cardKey !== lastCardKey) {
      lastCardKey = cardKey;
      void surface
        .setHoverCard({
          title,
          subtitle,
          badge,
          action: { label: actionLabel, command: "pause", icon: actionIcon },
          secondaryAction: { label: text.stop, command: "stop" },
        })
        .catch(ignore);
    }
  }

  function celebrate(phase: Phase) {
    if (!surface) return;
    const tone = phase === "focus" ? "success" : "accent";
    void surface.setGlow({ tone, pulse: true, ttlMs: 8_000 }).catch(ignore);
  }

  return { sync, celebrate };
}
