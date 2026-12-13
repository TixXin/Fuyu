import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { appearanceV1, mediaV1, timersV1, type MascotMoodEntry } from "@fuyu/plugin-services";
import { windowServices } from "../plugin-kernel/services";
import { centerMoodChangesAt, type AgentActivity } from "./centerSettings";
import {
  MOOD_PRIORITY,
  agentMoodSignal,
  arbitrateMood,
  getMoodSignals,
  nextMoodExpiry,
  subscribeMoodSignals,
  toCenterMood,
  type MoodSignal,
} from "./moodBus";
import type { CenterMood } from "./patterns";

export function usePetMood(agents: readonly AgentActivity[], enabled: boolean, doze = false): CenterMood {
  const [now, setNow] = useState(() => Date.now());
  const [pluginMoods, setPluginMoods] = useState<readonly MascotMoodEntry[]>([]);
  const [musicPlaying, setMusicPlaying] = useState(false);
  const [timerRunning, setTimerRunning] = useState(false);
  const busSignals = useSyncExternalStore(subscribeMoodSignals, getMoodSignals, getMoodSignals);

  useEffect(() => {
    if (enabled) setNow(Date.now());
  }, [agents, enabled, pluginMoods, musicPlaying, timerRunning, busSignals]);

  useEffect(() => {
    if (!enabled) return;
    let cancelled = false;
    const appearance = windowServices.get(appearanceV1);
    const media = windowServices.get(mediaV1);
    const timers = windowServices.get(timersV1);

    const sync = () => {
      if (windowServices.has(appearanceV1.name)) {
        void appearance.moods().then((entries) => {
          if (!cancelled && Array.isArray(entries)) setPluginMoods(entries);
        }, () => undefined);
      }
      if (windowServices.has(mediaV1.name)) {
        void media.nowPlaying({ includeCover: false }).then((playing) => {
          if (!cancelled) setMusicPlaying(Boolean(playing?.playing));
        }, () => undefined);
      }
      if (windowServices.has(timersV1.name)) {
        void timers.list().then((state) => {
          if (!cancelled) {
            const running = Array.isArray(state?.timers) && state.timers.some((timer) => timer.runningSince !== null && !timer.hidden);
            setTimerRunning(running);
          }
        }, () => undefined);
      }
    };

    const offMood = appearance.on("moodChanged", (payload) => {
      if (!cancelled && Array.isArray(payload?.entries)) setPluginMoods(payload.entries);
    });
    const offMedia = media.on("changed", (playing) => {
      if (!cancelled) setMusicPlaying(Boolean(playing?.playing));
    });
    const offTimers = timers.on("changed", (state) => {
      if (!cancelled) {
        const running = Array.isArray(state?.timers) && state.timers.some((timer) => timer.runningSince !== null && !timer.hidden);
        setTimerRunning(running);
      }
    });
    sync();
    const offWatch = windowServices.watch(sync);
    return () => {
      cancelled = true;
      offMood();
      offMedia();
      offTimers();
      offWatch();
    };
  }, [enabled]);

  const signals = useMemo<MoodSignal[]>(() => {
    const list: MoodSignal[] = [...busSignals];
    const agent = agentMoodSignal(agents, now);
    if (agent) list.push(agent);
    if (timerRunning) {
      list.push({ id: "builtin:timer", source: "timer", kind: "focus", mood: "focus", priority: MOOD_PRIORITY.focus, updatedAt: now });
    }
    if (musicPlaying) {
      list.push({ id: "builtin:music", source: "music", kind: "music", mood: "playing", priority: MOOD_PRIORITY.music, updatedAt: now });
    }
    for (const entry of pluginMoods) {
      list.push({
        id: entry.id,
        source: entry.source,
        kind: entry.plugin ? "plugin" : "system",
        mood: entry.mood,
        priority: entry.priority,
        updatedAt: entry.updatedAt,
        expiresAt: entry.expiresAt,
      });
    }
    return list;
  }, [agents, now, timerRunning, musicPlaying, pluginMoods, busSignals]);

  useEffect(() => {
    if (!enabled) return;
    const centerChange = centerMoodChangesAt(agents, now, doze);
    const moodExpiry = nextMoodExpiry(signals, now);
    const changesAt = centerChange === null
      ? moodExpiry
      : moodExpiry === null
        ? centerChange
        : Math.min(centerChange, moodExpiry);
    if (changesAt === null) return;
    const timer = window.setTimeout(() => setNow(Date.now()), Math.max(0, changesAt - Date.now()));
    return () => window.clearTimeout(timer);
  }, [agents, enabled, now, doze, signals]);

  return useMemo(() => (enabled ? toCenterMood(arbitrateMood(signals, { now, doze })) : "idle"), [enabled, signals, now, doze]);
}
