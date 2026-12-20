import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import {
  commandsV1,
  islandSurfaceV1,
  type IslandSurfaceGlowTone,
  type IslandSurfaceLineSegment,
  type IslandSurfaceSnapshot,
} from "@fuyu/plugin-services";
import { useNoticePause } from "../../../lib/notice-pause/useNoticePause";
import type { IslandSettings } from "../../../lib/settings/types";
import { surfacePolicyOf } from "../../../lib/plugin-surface-prefs/prefs";
import { rememberSurfacePlugin, syncPluginSurfaceDemotions } from "../../../lib/plugin-surface-prefs/storage";
import { notifyPluginSurfacePrefsChanged, usePluginSurfacePrefs } from "../../../lib/plugin-surface-prefs/usePluginSurfacePrefs";
import {
  SURFACE_LINE_ITEM,
  SURFACE_TRAIL_ITEM,
  mapSurfaceSnapshot,
  type ActivePluginSurfaceLine,
  type SurfaceActionBinding,
} from "../islandSurfaceBridge";
import { collectOwnedPluginPages } from "../islandSurfaceAmbient";
import { subscribeIslandIdleTucked, subscribeIslandIdleTuckMs } from "../islandIdleTuck";
import {
  clearPluginRevealActivated,
  consumeManualTuckDismiss,
  dismissedPluginRevealKeys,
  releasePluginRevealSuppression,
  subscribeIslandManualTuck,
  type ActivePluginReveal,
} from "../islandSurfaceDismiss";
import { windowServices } from "../services";
import { defineSlot } from "../slots";
import { useIslandAction, useIslandContributions } from "../useIslandContributions";
import { useSlotEntries } from "../useSlotEntries";
import {
  SURFACE_ICONS,
  SurfaceTrailButton,
  setActiveSurfaceSideRows,
  setActiveSurfaceTrail,
} from "./surfaceAmbientViews";
import "./surfaceRunner.css";

const OWNER = "plugin-kernel";
const pageSlot = defineSlot("island.page/v1");
const lineSlot = defineSlot("island.line/v1");

let currentLine: ActivePluginSurfaceLine | null = null;
const lineListeners = new Set<() => void>();

function sameSegments(a?: readonly IslandSurfaceLineSegment[], b?: readonly IslandSurfaceLineSegment[]): boolean {
  if (a === b) return true;
  if (!a || !b || a.length !== b.length) return false;
  return JSON.stringify(a) === JSON.stringify(b);
}

function setActiveSurfaceLine(next: ActivePluginSurfaceLine | null) {
  if (
    currentLine?.plugin === next?.plugin &&
    currentLine?.text === next?.text &&
    currentLine?.icon === next?.icon &&
    currentLine?.command === next?.command &&
    currentLine?.lane === next?.lane &&
    sameSegments(currentLine?.segments, next?.segments)
  ) {
    return;
  }
  currentLine = next;
  for (const listener of [...lineListeners]) listener();
}

function subscribeLine(listener: () => void) {
  lineListeners.add(listener);
  return () => lineListeners.delete(listener);
}

function readLine() {
  return currentLine;
}

function toneClass(tone?: IslandSurfaceGlowTone): string {
  return tone ? ` plugin-surface-line__tone--${tone}` : "";
}

function formatCountdown(targetAt: number, now: number): string {
  const sec = Math.max(0, Math.ceil((targetAt - now) / 1_000));
  const mm = Math.floor(sec / 60);
  const ss = String(sec % 60).padStart(2, "0");
  return `${mm}:${ss}`;
}

function SurfaceLineView() {
  const line = useSyncExternalStore(subscribeLine, readLine, readLine);
  const hasCountdown = Boolean(line?.segments?.some((seg) => seg.kind === "countdown"));
  const [tick, setTick] = useState(() => Date.now());

  useEffect(() => {
    if (!hasCountdown) return;
    setTick(Date.now());
    const timer = window.setInterval(() => setTick(Date.now()), 1_000);
    return () => window.clearInterval(timer);
  }, [hasCountdown]);

  if (!line) return null;
  if (line.segments && line.segments.length > 0) {
    return (
      <span
        className="plugin-surface-line"
        data-plugin={line.plugin}
        data-lane={line.lane}
        data-icon={line.icon || undefined}
      >
        {line.segments.map((segment, index) => {
          if (segment.kind === "icon") {
            const Icon = SURFACE_ICONS[segment.icon.toLowerCase()];
            return (
              <span
                key={`i-${index}`}
                className={`plugin-surface-line__icon${toneClass(segment.tone)}`}
                data-segment="icon"
                data-icon={segment.icon}
                aria-hidden="true"
              >
                {Icon ? <Icon size={12} strokeWidth={2} /> : <span className="plugin-surface-line__dot" />}
              </span>
            );
          }
          if (segment.kind === "progress") {
            const pct = Math.round(Math.min(1, Math.max(0, segment.value)) * 100);
            return (
              <span key={`p-${index}`} className="plugin-surface-line__progress" data-segment="progress">
                {segment.label ? <span className="plugin-surface-line__seg-label">{segment.label}</span> : null}
                <span className="plugin-surface-line__meter" aria-hidden="true">
                  <span className="plugin-surface-line__meter-fill" style={{ width: `${pct}%` }} />
                </span>
                <span className="plugin-surface-line__value">{pct}%</span>
              </span>
            );
          }
          if (segment.kind === "countdown") {
            return (
              <span key={`c-${index}`} className="plugin-surface-line__countdown" data-segment="countdown">
                {segment.label ? <span className="plugin-surface-line__seg-label">{segment.label}</span> : null}
                <span className="plugin-surface-line__value">{formatCountdown(segment.targetAt, tick)}</span>
              </span>
            );
          }
          return (
            <span key={`t-${index}`} className={`plugin-surface-line__text${toneClass(segment.tone)}`} data-segment="text">
              {segment.text}
            </span>
          );
        })}
      </span>
    );
  }
  return (
    <span className="plugin-surface-line" data-plugin={line.plugin} data-lane={line.lane} data-icon={line.icon || undefined}>
      <span className="plugin-surface-line__text">{line.text}</span>
    </span>
  );
}

lineSlot.add({ id: SURFACE_LINE_ITEM, component: SurfaceLineView });
lineSlot.add({ id: SURFACE_TRAIL_ITEM, component: SurfaceTrailButton });

function ActionBinder({ id, binding }: { id: string; binding: SurfaceActionBinding }) {
  useIslandAction(id, () => {
    if (binding.feedbackKind === "action") clearPluginRevealActivated(binding.plugin);
    void windowServices
      .get(islandSurfaceV1)
      .reportFeedback({ plugin: binding.plugin, kind: binding.feedbackKind })
      .catch(() => undefined);
    void windowServices
      .get(commandsV1)
      .run({ plugin: binding.plugin, command: binding.command })
      .catch((error: unknown) => console.error(`Failed to run surface command ${binding.plugin}:${binding.command}`, error));
  });
  return null;
}

export function IslandSurfaceRunner({
  quiet,
  settings,
}: {
  quiet?: boolean;
  settings?: Pick<IslandSettings, "islandMotion" | "noticePulse">;
} = {}) {
  const prefs = usePluginSurfacePrefs();
  const { paused } = useNoticePause();
  const dnd = Boolean(quiet) || paused;
  const allowTint = settings ? settings.noticePulse !== false && settings.islandMotion !== "none" : true;
  const [snapshot, setSnapshot] = useState<IslandSurfaceSnapshot | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const pages = useSlotEntries(pageSlot);

  const { pagesByPlugin, ownedPagesByPlugin, ownedPagesPolicy } = useMemo(
    () => collectOwnedPluginPages(pages),
    [pages],
  );

  const policySyncedRef = useRef(false);

  useEffect(() => {
    const surface = windowServices.get(islandSurfaceV1);
    let cancelled = false;
    const applySnapshot = (next: IslandSurfaceSnapshot) => {
      if (cancelled) return;
      let changed = false;
      for (const item of next.plugins) {
        if (rememberSurfacePlugin(item.plugin)) changed = true;
      }
      if (syncPluginSurfaceDemotions(next.demotions, { authoritative: policySyncedRef.current })) changed = true;
      if (changed) notifyPluginSurfacePrefsChanged();
      setNow(Date.now());
      setSnapshot(next);
    };
    const off = surface.on("changed", applySnapshot);
    const sync = () => {
      void surface.snapshot().then(applySnapshot, () => undefined);
    };
    sync();
    const offServices = windowServices.watch(() => {
      policySyncedRef.current = false;
      sync();
    });
    return () => {
      cancelled = true;
      off();
      offServices();
    };
  }, []);

  useEffect(() => {
    const surface = windowServices.get(islandSurfaceV1);
    const policy = { ...surfacePolicyOf(prefs, dnd), allowTint, ownedPages: ownedPagesPolicy };
    let cancelled = false;
    const push = () => {
      void surface
        .setPolicy(policy)
        .then(() => {
          if (cancelled || policySyncedRef.current) return;
          policySyncedRef.current = true;
          void surface.snapshot().then((next) => {
            if (cancelled) return;
            if (syncPluginSurfaceDemotions(next.demotions, { authoritative: true })) {
              notifyPluginSurfacePrefsChanged();
            }
            setNow(Date.now());
            setSnapshot(next);
          }, () => undefined);
        })
        .catch(() => undefined);
    };
    push();
    const offServices = windowServices.watch(push);
    return () => {
      cancelled = true;
      offServices();
    };
  }, [prefs, dnd, allowTint, ownedPagesPolicy]);

  const [dismissedReveals, setDismissedReveals] = useState(dismissedPluginRevealKeys);
  const mapped = useMemo(
    () => mapSurfaceSnapshot(snapshot, prefs, { now, pagesByPlugin, ownedPagesByPlugin, dnd, allowTint, dismissedReveals }),
    [snapshot, prefs, pagesByPlugin, ownedPagesByPlugin, now, dnd, allowTint, dismissedReveals],
  );

  const lastActiveRevealRef = useRef<ActivePluginReveal | null>(null);
  useEffect(() => {
    if (mapped.activeReveal) lastActiveRevealRef.current = mapped.activeReveal;
    else releasePluginRevealSuppression();
  }, [mapped.activeReveal, dismissedReveals]);

  useEffect(() => {
    return subscribeIslandManualTuck(() => {
      const dismissed = consumeManualTuckDismiss(lastActiveRevealRef.current, Date.now());
      setDismissedReveals(dismissedPluginRevealKeys());
      if (!dismissed) return;
      void windowServices
        .get(islandSurfaceV1)
        .reportFeedback({ plugin: dismissed, kind: "dismiss" })
        .catch(() => undefined);
    });
  }, []);

  useEffect(() => {
    return subscribeIslandIdleTuckMs((ms) => {
      if (ms === null || ms <= 0) return;
      void windowServices.get(islandSurfaceV1).setPolicy({ idleTuckMs: ms }).catch(() => undefined);
    });
  }, []);

  useEffect(() => {
    return subscribeIslandIdleTucked(() => {
      void windowServices.get(islandSurfaceV1).setPolicy({ idleTucked: true }).catch(() => undefined);
    });
  }, []);

  useEffect(() => {
    setActiveSurfaceLine(mapped.activeLine);
    return () => setActiveSurfaceLine(null);
  }, [mapped.activeLine]);

  useEffect(() => {
    setActiveSurfaceTrail(mapped.activeTrail);
    return () => setActiveSurfaceTrail(null);
  }, [mapped.activeTrail]);

  useEffect(() => {
    setActiveSurfaceSideRows(mapped.sideRows);
    return () => setActiveSurfaceSideRows([]);
  }, [mapped.sideRows]);

  useEffect(() => {
    if (mapped.nextExpiryAt === null) return;
    const wait = Math.max(25, mapped.nextExpiryAt - Date.now() + 25);
    const timer = window.setTimeout(() => setNow(Date.now()), wait);
    return () => window.clearTimeout(timer);
  }, [mapped.nextExpiryAt]);

  useIslandContributions(OWNER, "plugin-kernel.surface", mapped.contributions);

  return (
    <>
      {Object.entries(mapped.actions).map(([id, binding]) => (
        <ActionBinder key={id} id={id} binding={binding} />
      ))}
    </>
  );
}
