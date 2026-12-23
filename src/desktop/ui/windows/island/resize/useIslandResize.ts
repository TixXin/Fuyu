import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { AGENT_NOTICE_DEFAULT_WIDTH, AGENT_NOTICE_MIN_HEIGHT, AGENT_NOTICE_MIN_WIDTH } from "../../../lib/settings/agentSettings.ts";
import {
  DEFAULT_COLLAPSED_FIXED_WIDTH,
  DEFAULT_COLLAPSED_STRIP_PERCENT,
  MAX_COLLAPSED_STRIP_PERCENT,
  MIN_COLLAPSED_FIXED_WIDTH,
  MIN_COLLAPSED_STRIP_PERCENT,
  MIN_COLLAPSED_WIDTH_EXTRA,
  MIN_NOTCH_WING_MAX,
  MIN_PANEL_WIDTH,
} from "../../../lib/settings/settingsLimits.ts";
import { DEFAULT_SETTINGS } from "../../../lib/settings/settingsDefaults.ts";
import { MIN_PAGE_PANEL_HEIGHT, withPageSize } from "../../../lib/settings/pageSizes.ts";
import type { CollapsedWidthMode, IslandSettings, PanelPageSize } from "../../../lib/settings/types";
import { clamp } from "../../../utils/number.ts";
import { throttle } from "../../../utils/throttle.ts";
import { listenIslandResize, type IslandResizeDelta } from "../api";
import { maxCollapsedBarWidth, maxCollapsedWidthExtra, maxExpandedIslandHeight, maxExpandedIslandWidth, maxNotchWingWidth } from "../layout";
import { screenRoom } from "../../../lib/settings/panelRoom.ts";
import { defaultPageSize, pageSizeKey } from "../pageSize";
import { collapsedDetents, heightDetents, notchWingDetents, panelPresets, snap, snapPreset, widthDetents, type PresetId } from "./detents.ts";
import { endResizeDrag, getResizeState, setResizeLabel, type ResizeLabel } from "./session.ts";

const RESIZING_CLASS = "island-resizing";
const RESIZE_THROTTLE_MS = 16;

export type IslandResizeModel = ReturnType<typeof useIslandResize>;

type BarKey = "collapsedWidthExtra" | "collapsedFixedWidth" | "collapsedStripPercent" | "notchWingMax";

function barKey(notch: boolean, widthMode: CollapsedWidthMode, onTaskbar: boolean): BarKey {
  if (notch) return "notchWingMax";
  if (!onTaskbar && widthMode === "fixed") return "collapsedFixedWidth";
  if (!onTaskbar && widthMode === "strip") return "collapsedStripPercent";
  return "collapsedWidthExtra";
}

export type PopupResizeTarget = {
  active: boolean;
  width: number;
  height: number;
  remember: boolean;
};

export type PopupSizeOverride = {
  width: number | null;
  height: number | null;
  dragHeight: number | null;
};

const NO_POPUP_OVERRIDE: PopupSizeOverride = { width: null, height: null, dragHeight: null };

export function useIslandResize(
  settings: IslandSettings,
  setSettings: Dispatch<SetStateAction<IslandSettings>>,
  page: string,
  pageSize: PanelPageSize,
  notch: boolean,
  onTaskbar = false,
  popupTarget?: PopupResizeTarget,
  notchWingCap?: number,
) {
  const [popupOverride, setPopupOverride] = useState<PopupSizeOverride>(NO_POPUP_OVERRIDE);
  const popupActive = popupTarget?.active === true;
  useEffect(() => {
    if (!popupActive) setPopupOverride(NO_POPUP_OVERRIDE);
  }, [popupActive]);

  const model = useMemo(() => {
    const width = { min: popupActive ? AGENT_NOTICE_MIN_WIDTH : MIN_PANEL_WIDTH, max: maxExpandedIslandWidth(settings.expandedScale) };
    const height = { min: popupActive ? AGENT_NOTICE_MIN_HEIGHT : MIN_PAGE_PANEL_HEIGHT, max: maxExpandedIslandHeight(settings.expandedScale) };
    const key = barKey(notch, settings.collapsedWidthMode, onTaskbar);
    const collapsed = key === "notchWingMax"
      ? { min: MIN_NOTCH_WING_MAX, max: notchWingCap ?? maxNotchWingWidth(settings.collapsedScale) }
      : key === "collapsedFixedWidth"
        ? { min: MIN_COLLAPSED_FIXED_WIDTH, max: maxCollapsedBarWidth(settings.collapsedScale, { onTaskbar }) }
        : key === "collapsedStripPercent"
          ? { min: MIN_COLLAPSED_STRIP_PERCENT, max: MAX_COLLAPSED_STRIP_PERCENT }
          : { min: MIN_COLLAPSED_WIDTH_EXTRA, max: maxCollapsedWidthExtra(settings.collapsedScale, { onTaskbar }) };
    const fallback = popupActive ? { width: AGENT_NOTICE_DEFAULT_WIDTH, height: 320 } : defaultPageSize(settings, pageSizeKey(settings, page));
    return {
      notch,
      barKey: key,
      limits: { width, height, collapsed },
      widths: widthDetents(fallback.width, width),
      heights: heightDetents(fallback.height, height),
      collapsedSteps: key === "notchWingMax"
        ? notchWingDetents(DEFAULT_SETTINGS.notchWingMax, collapsed)
        : key === "collapsedWidthExtra"
          ? collapsedDetents(collapsed)
          : [],
      presets: panelPresets(fallback, width, height),
    };
  }, [notch, notchWingCap, onTaskbar, page, popupActive, settings]);

  const latest = useRef({ settings, setSettings, page, pageSize, model, popupTarget, popupOverride });
  useLayoutEffect(() => {
    latest.current = { settings, setSettings, page, pageSize, model, popupTarget, popupOverride };
  });

  const savePanel = useCallback((size: PanelPageSize) => {
    const { setSettings: save, page: currentPage } = latest.current;
    save((current) => {
      const key = pageSizeKey(current, currentPage);
      const saved = current.pageSizes[key];
      if (saved?.width === size.width && saved?.height === size.height) return current;
      return { ...current, pageSizes: withPageSize(current.pageSizes, key, size) };
    });
  }, []);

  const savePopup = useCallback((nextWidth: number | null, nextHeight: number | null, dragHeight: number | null) => {
    const target = latest.current.popupTarget;
    if (!target?.active) return;
    if (target.remember) {
      latest.current.setSettings((current) => {
        const width = nextWidth ?? current.agentNoticeWidth;
        const maxHeight = nextHeight ?? current.agentNoticeMaxHeight;
        if (width === current.agentNoticeWidth && maxHeight === current.agentNoticeMaxHeight) return current;
        return { ...current, agentNoticeWidth: width, agentNoticeMaxHeight: maxHeight };
      });
      setPopupOverride((current) => (current.dragHeight === dragHeight && current.width === null && current.height === null ? current : { width: null, height: null, dragHeight }));
      return;
    }
    setPopupOverride((current) => ({
      width: nextWidth ?? current.width,
      height: nextHeight ?? current.height,
      dragHeight,
    }));
  }, []);

  const saveCollapsed = useCallback((value: number) => {
    const { setSettings: save, model: m } = latest.current;
    save((current) => (value === current[m.barKey] ? current : { ...current, [m.barKey]: value }));
  }, []);

  const startRef = useRef<{ width: number; height: number; extra: number } | null>(null);

  useEffect(() => {
    let cancelled = false;
    let stop: (() => void) | undefined;
    const apply = ({ width, height, collapsed, done }: IslandResizeDelta) => {
      const { settings: current, pageSize: size, model: m, popupTarget: target, popupOverride: override } = latest.current;
      const baseWidth = target?.active ? (override.width ?? target.width) : size.width;
      const baseHeight = target?.active ? (override.height ?? override.dragHeight ?? target.height) : size.height;
      const start = (startRef.current ??= { width: baseWidth, height: baseHeight, extra: current[m.barKey] });
      const spec = getResizeState().drag;
      document.documentElement.classList.toggle(RESIZING_CLASS, !done);
      if (done) startRef.current = null;
      const label: ResizeLabel = {};
      if (collapsed) {
        if (m.barKey === "collapsedStripPercent") {
          const room = Math.max(400, screenRoom().width / Math.max(0.1, current.collapsedScale));
          const nextPercent = start.extra + (width / room) * 100;
          saveCollapsed(clamp(Math.round(nextPercent), m.limits.collapsed.min, m.limits.collapsed.max));
        } else {
          const perSide = m.notch ? 2 : 1;
          const snapped = snap(start.extra + width / perSide, m.collapsedSteps, spec?.preset ? 16 / perSide : undefined);
          if (snapped.detent) label.width = snapped.detent;
          saveCollapsed(clamp(Math.round(snapped.value), m.limits.collapsed.min, m.limits.collapsed.max));
        }
      } else {
        let next = { width: start.width + width, height: start.height + height };
        const preset = spec?.preset ? snapPreset(next.width, next.height, m.presets) : null;
        if (preset) {
          next = { width: preset.width, height: preset.height };
          label.preset = preset.id;
        } else {
          const w = width !== 0 ? snap(next.width, m.widths) : { value: next.width, detent: null };
          const h = height !== 0 ? snap(next.height, m.heights) : { value: next.height, detent: null };
          next = { width: w.value, height: h.value };
          if (w.detent) label.width = w.detent;
          if (h.detent) label.height = h.detent;
        }
        const clampedWidth = clamp(Math.round(next.width), m.limits.width.min, m.limits.width.max);
        const clampedHeight = clamp(Math.round(next.height), m.limits.height.min, m.limits.height.max);
        if (target?.active) {
          savePopup(width !== 0 || preset ? clampedWidth : null, height !== 0 || preset ? clampedHeight : null, height !== 0 || preset ? clampedHeight : null);
        } else {
          savePanel({ width: clampedWidth, height: clampedHeight });
        }
      }
      setResizeLabel(label);
      if (done) endResizeDrag();
    };
    const throttled = throttle(apply, RESIZE_THROTTLE_MS);
    void listenIslandResize((delta) => {
      if (delta.done) {
        throttled.cancel();
        apply(delta);
        return;
      }
      throttled(delta);
    })
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch((error: unknown) => console.error("Failed to listen for island resizing", error));
    return () => {
      cancelled = true;
      throttled.cancel();
      stop?.();
      document.documentElement.classList.remove(RESIZING_CLASS);
    };
  }, [savePanel, savePopup, saveCollapsed]);

  const applyPreset = useCallback((id: PresetId) => {
    const { model: m, popupTarget: target } = latest.current;
    if (target?.active && id === "default") {
      if (target.remember) {
        latest.current.setSettings((current) => ({ ...current, agentNoticeWidth: AGENT_NOTICE_DEFAULT_WIDTH, agentNoticeMaxHeight: 0 }));
      }
      setPopupOverride(NO_POPUP_OVERRIDE);
      setResizeLabel({ preset: id });
      return;
    }
    const preset = m.presets.find((entry) => entry.id === id);
    if (!preset) return;
    if (target?.active) savePopup(preset.width, preset.height, preset.height);
    else savePanel({ width: preset.width, height: preset.height });
    setResizeLabel({ preset: id });
  }, [savePanel, savePopup]);

  const applyCollapsed = useCallback((extra: number) => {
    const { limits, collapsedSteps, barKey: key } = latest.current.model;
    const raw = extra === 0 && key === "collapsedFixedWidth"
      ? DEFAULT_COLLAPSED_FIXED_WIDTH
      : extra === 0 && key === "collapsedStripPercent"
        ? DEFAULT_COLLAPSED_STRIP_PERCENT
        : extra;
    const value = clamp(Math.round(raw), limits.collapsed.min, limits.collapsed.max);
    saveCollapsed(value);
    setResizeLabel({ width: collapsedSteps.find((step) => step.value === value)?.id });
  }, [saveCollapsed]);

  const nudge = useCallback((collapsed: boolean, dx: number, dy: number) => {
    const { settings: current, pageSize: size, model: m, popupTarget: target, popupOverride: override } = latest.current;
    if (collapsed) {
      applyCollapsed(current[m.barKey] + (m.notch ? Math.round(dx / 2) : dx));
      return;
    }
    const baseWidth = target?.active ? (override.width ?? target.width) : size.width;
    const baseHeight = target?.active ? (override.height ?? override.dragHeight ?? target.height) : size.height;
    const width = clamp(baseWidth + dx, m.limits.width.min, m.limits.width.max);
    const height = clamp(baseHeight + dy, m.limits.height.min, m.limits.height.max);
    if (target?.active) savePopup(dx !== 0 ? width : null, dy !== 0 ? height : null, dy !== 0 ? height : null);
    else savePanel({ width, height });
    setResizeLabel({
      width: m.widths.find((detent) => detent.value === width)?.id,
      height: m.heights.find((detent) => detent.value === height)?.id,
    });
  }, [applyCollapsed, savePanel, savePopup]);

  const snapshot = useCallback(() => {
    const { pageSizes, collapsedWidthExtra, collapsedFixedWidth, collapsedStripPercent, notchWingMax, agentNoticeWidth, agentNoticeMaxHeight } = latest.current.settings;
    return { pageSizes, collapsedWidthExtra, collapsedFixedWidth, collapsedStripPercent, notchWingMax, agentNoticeWidth, agentNoticeMaxHeight };
  }, []);
  const restore = useCallback((saved: Pick<IslandSettings, "pageSizes" | BarKey | "agentNoticeWidth" | "agentNoticeMaxHeight">) => {
    latest.current.setSettings((current) => ({ ...current, ...saved }));
  }, []);

  return { ...model, popupOverride, applyPreset, applyCollapsed, nudge, snapshot, restore };
}
