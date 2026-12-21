import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { getPluginHostConnection } from "../../features/plugin-kernel/api";
import { pluginRuntime } from "../../features/plugin-kernel/runtime";
import { settingsLayouts } from "../../features/plugin-kernel/settingsSlots";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";
import { setSettingsWindowLayout, showSettingsWindow } from "./api";
import { DEFAULT_SETTINGS_LAYOUT, hasNativeDefaultSize, isBuiltinSettingsLayout, type SettingsLayout } from "./island-first/storage";
import { useSettingsLayout } from "./island-first/useSettingsLayout";
import {
  EXTERNAL_LAYOUT_WAIT_MS,
  findLayoutEntry,
  isEscapeLayoutShortcut,
  layoutDefaultSize,
  resolveActiveLayout,
  shouldWaitForExternalLayout,
} from "./layoutModel";
import { marketClient } from "./pluginMarketActions";
import type { LayoutCrashNotice } from "./SettingsLayoutGuardBanner";

function hasVisibleHostSwitch(root: HTMLElement | null): boolean {
  if (!root) return false;
  const buttons = root.querySelectorAll<HTMLElement>(".layout-switch__button");
  for (const button of buttons) {
    if (button.closest(".settings-layout-escape-switch")) continue;
    const rect = button.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) continue;
    const style = window.getComputedStyle(button);
    if (style.display === "none" || style.visibility === "hidden" || parseFloat(style.opacity) === 0) continue;
    return true;
  }
  return false;
}

export function useActiveSettingsLayout({
  reducedMotion,
  stageRef,
  onInitialCategory,
}: {
  reducedMotion: boolean;
  stageRef: RefObject<HTMLElement | null>;
  onInitialCategory?: (category: string) => void;
}) {
  const [preferredLayout, savePreferredLayout] = useSettingsLayout();
  const entries = useSlotEntries(settingsLayouts);
  const [safeMode, setSafeMode] = useState(false);
  const [waitTimedOut, setWaitTimedOut] = useState(false);
  const [failedIds, setFailedIds] = useState<ReadonlySet<string>>(() => new Set());
  const [crashNotice, setCrashNotice] = useState<LayoutCrashNotice | null>(null);
  const [escapedNotice, setEscapedNotice] = useState(false);
  const [entering, setEntering] = useState(false);
  const [missingSwitch, setMissingSwitch] = useState(false);

  const shownRef = useRef(false);
  const lastSyncedIdRef = useRef<string | null>(null);
  const userSwitchedRef = useRef(false);

  useEffect(() => {
    void pluginRuntime("settings");
    let cancelled = false;
    void getPluginHostConnection()
      .then((info) => {
        if (!cancelled) setSafeMode(Boolean(info?.safeMode));
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  const waiting = shouldWaitForExternalLayout(preferredLayout, entries, { safeMode, timedOut: waitTimedOut, failedIds });

  useEffect(() => {
    if (!waiting) return;
    const timer = window.setTimeout(() => setWaitTimedOut(true), EXTERNAL_LAYOUT_WAIT_MS);
    return () => window.clearTimeout(timer);
  }, [waiting]);

  const resolved = useMemo(
    () => resolveActiveLayout(preferredLayout, entries, { safeMode, failedIds }),
    [entries, failedIds, preferredLayout, safeMode],
  );
  const activeEntry = resolved.activeEntry;
  const activeId = resolved.activeId;
  const activeDefaultSize = useMemo(
    () => (activeEntry && !hasNativeDefaultSize(activeId) ? layoutDefaultSize(activeEntry) : undefined),
    [activeEntry, activeId],
  );

  useEffect(() => {
    if (waiting || shownRef.current) return;
    shownRef.current = true;
    lastSyncedIdRef.current = activeId;
    if (activeEntry?.external && typeof activeEntry.initialCategory === "string" && onInitialCategory) {
      onInitialCategory(activeEntry.initialCategory);
    }
    void setSettingsWindowLayout(activeId, false, activeDefaultSize)
      .catch((error) => {
        console.error("Failed to size settings window for layout", error);
      })
      .finally(() => {
        void showSettingsWindow().catch((error) => {
          console.error("Failed to show settings window", error);
        });
      });
  }, [activeDefaultSize, activeEntry, activeId, onInitialCategory, waiting]);

  useEffect(() => {
    if (!shownRef.current || waiting) return;
    if (lastSyncedIdRef.current === activeId) return;
    lastSyncedIdRef.current = activeId;
    const animate = !reducedMotion;
    if (!userSwitchedRef.current) setEntering(true);
    void setSettingsWindowLayout(activeId, animate, activeDefaultSize).catch((error) => {
      console.error("Failed to resize settings window for layout", error);
    });
  }, [activeDefaultSize, activeId, reducedMotion, waiting]);

  const switchLayout = useCallback(
    (next: SettingsLayout) => {
      userSwitchedRef.current = true;
      setEscapedNotice(false);
      if (next === activeId && next === preferredLayout) return;
      if (failedIds.has(next)) {
        setFailedIds((prev) => {
          const copy = new Set(prev);
          copy.delete(next);
          return copy;
        });
      }
      if (next === DEFAULT_SETTINGS_LAYOUT) setCrashNotice(null);
      setEntering(true);
      savePreferredLayout(next);
      const entry = findLayoutEntry(next, entries);
      const nextDefaultSize = entry && !hasNativeDefaultSize(next) ? layoutDefaultSize(entry) : undefined;
      if (shownRef.current) {
        lastSyncedIdRef.current = next;
        void setSettingsWindowLayout(next, !reducedMotion, nextDefaultSize).catch((error) => {
          console.error("Failed to resize settings window for layout", error);
        });
      }
    },
    [activeId, entries, failedIds, preferredLayout, reducedMotion, savePreferredLayout],
  );

  const onLayoutCrash = useCallback(
    (layoutId: string, owner: string, error: unknown) => {
      const message = error instanceof Error ? error.message : String(error ?? "");
      setFailedIds((prev) => (prev.has(layoutId) ? prev : new Set([...prev, layoutId])));
      setCrashNotice({ layoutId, pluginId: owner, message });
      setEscapedNotice(false);
      setEntering(false);
      if (shownRef.current && lastSyncedIdRef.current !== DEFAULT_SETTINGS_LAYOUT) {
        lastSyncedIdRef.current = DEFAULT_SETTINGS_LAYOUT;
        void setSettingsWindowLayout(DEFAULT_SETTINGS_LAYOUT, false).catch(() => undefined);
      }
    },
    [],
  );

  const disableCrashedPlugin = useCallback((pluginId: string) => {
    void marketClient
      .setEnabled({ id: pluginId, enabled: false })
      .catch((error: unknown) => console.error(`Failed to disable layout plugin ${pluginId}`, error))
      .finally(() => {
        savePreferredLayout(DEFAULT_SETTINGS_LAYOUT);
        setCrashNotice(null);
      });
  }, [savePreferredLayout]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!isEscapeLayoutShortcut(event)) return;
      event.preventDefault();
      event.stopPropagation();
      userSwitchedRef.current = true;
      setCrashNotice(null);
      setEscapedNotice(true);
      if (preferredLayout !== DEFAULT_SETTINGS_LAYOUT || activeId !== DEFAULT_SETTINGS_LAYOUT) {
        setEntering(true);
        savePreferredLayout(DEFAULT_SETTINGS_LAYOUT);
        if (shownRef.current) {
          lastSyncedIdRef.current = DEFAULT_SETTINGS_LAYOUT;
          void setSettingsWindowLayout(DEFAULT_SETTINGS_LAYOUT, !reducedMotion).catch(() => undefined);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [activeId, preferredLayout, reducedMotion, savePreferredLayout]);

  useEffect(() => {
    if (waiting || !activeEntry?.external) {
      setMissingSwitch(false);
      return;
    }
    const check = () => setMissingSwitch(!hasVisibleHostSwitch(stageRef.current));
    const raf = window.requestAnimationFrame(check);
    const root = stageRef.current;
    const observer = root && typeof MutationObserver !== "undefined" ? new MutationObserver(check) : null;
    if (root && observer) observer.observe(root, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "style", "hidden"] });
    return () => {
      window.cancelAnimationFrame(raf);
      observer?.disconnect();
    };
  }, [activeEntry, activeId, stageRef, waiting]);

  return {
    activeEntry,
    activeId,
    preferredLayout,
    safeMode,
    waiting,
    entering,
    crashNotice,
    escapedNotice,
    missingSwitch,
    isExternalActive: Boolean(activeEntry?.external),
    dismissGuardNotice: () => {
      setCrashNotice(null);
      setEscapedNotice(false);
    },
    switchLayout,
    onLayoutCrash,
    disableCrashedPlugin,
    isBuiltinPreferred: isBuiltinSettingsLayout(preferredLayout),
  };
}
