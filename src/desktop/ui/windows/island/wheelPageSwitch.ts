import type { PanelWheelSwitchModifiers } from "../../lib/settings/types";

export const WHEEL_THRESHOLD_PX = 50;
export const WHEEL_LINE_PX = 40;
export const WHEEL_SETTLE_MS = 450;
export const WHEEL_DISCRETE_DELTA_PX = 100;
export const WHEEL_DISCRETE_SETTLE_MS = 200;
export const WHEEL_DISCRETE_MIN_GAP_MS = 50;
export const WHEEL_EXTEND_MS = 150;
export const WHEEL_IDLE_RESET_MS = 200;

const WHEEL_LINE_STEP_PX = WHEEL_DISCRETE_DELTA_PX / 3;
const WHEEL_NOTCH_EPSILON = 0.05;

function isNearMultiple(value: number, step: number): boolean {
  const nearest = Math.round(value / step) * step;
  return nearest > 0 && Math.abs(value - nearest) <= WHEEL_NOTCH_EPSILON;
}

export function normalizeWheelDelta(deltaY: number, deltaX: number, deltaMode: number): number {
  const unit = deltaMode === 1 ? WHEEL_LINE_PX : deltaMode === 2 ? WHEEL_LINE_PX * 10 : 1;
  const primary = Math.abs(deltaY) >= Math.abs(deltaX) ? deltaY : deltaX;
  return primary * unit;
}

export function isDiscreteWheelDelta(deltaPx: number, deltaMode = 0, devicePixelRatio = 1): boolean {
  if (!Number.isFinite(deltaPx) || deltaPx === 0) return false;
  const abs = Math.abs(deltaPx);
  if (abs < WHEEL_THRESHOLD_PX) return false;
  if (deltaMode === 1 || deltaMode === 2) {
    return isNearMultiple(abs, WHEEL_LINE_PX);
  }
  if (abs >= WHEEL_DISCRETE_DELTA_PX - WHEEL_NOTCH_EPSILON && isNearMultiple(abs, 1)) {
    return true;
  }
  if (isNearMultiple(abs, WHEEL_LINE_STEP_PX)) {
    return true;
  }
  const dpr = Number.isFinite(devicePixelRatio) && devicePixelRatio > 0 ? devicePixelRatio : 1;
  if (dpr !== 1) {
    const physical = abs * dpr;
    if (
      physical >= 2 * WHEEL_LINE_STEP_PX - WHEEL_NOTCH_EPSILON &&
      (isNearMultiple(physical, WHEEL_LINE_STEP_PX) || isNearMultiple(physical, WHEEL_LINE_PX))
    ) {
      return true;
    }
  }
  return false;
}

export function stepPageIndex(current: number, step: -1 | 1, count: number): number {
  if (count <= 1) return current;
  return (((current + step) % count) + count) % count;
}

export function createWheelPageSwitchTracker() {
  let accum = 0;
  let lastAt = -Infinity;
  let lastDirection: -1 | 0 | 1 = 0;
  let settleUntil = -Infinity;
  let lastStep: -1 | 0 | 1 = 0;
  let discreteSettle = false;
  let settleStartedAt = -Infinity;

  return {
    feed(deltaPx: number, now: number, deltaMode = 0, devicePixelRatio = 1): -1 | 0 | 1 {
      if (!Number.isFinite(deltaPx) || deltaPx === 0) return 0;
      const direction: -1 | 1 = deltaPx > 0 ? 1 : -1;
      const discrete = isDiscreteWheelDelta(deltaPx, deltaMode, devicePixelRatio);
      const rapidSameDir = direction === lastDirection && now - lastAt < WHEEL_DISCRETE_MIN_GAP_MS;

      if (now < settleUntil) {
        if (lastStep !== 0 && direction !== lastStep) {
          settleUntil = -Infinity;
          lastStep = 0;
          discreteSettle = false;
          accum = 0;
        } else {
          if (!discreteSettle) {
            settleUntil = Math.max(settleUntil, now + WHEEL_EXTEND_MS);
          } else if (!discrete || rapidSameDir) {
            discreteSettle = false;
            settleUntil = Math.max(settleStartedAt + WHEEL_SETTLE_MS, now + WHEEL_EXTEND_MS);
          }
          accum = 0;
          lastAt = now;
          lastDirection = direction;
          return 0;
        }
      }

      if (now - lastAt > WHEEL_IDLE_RESET_MS || (accum !== 0 && Math.sign(deltaPx) !== Math.sign(accum))) {
        accum = 0;
      }
      const singleDiscreteStep = accum === 0 && discrete && !rapidSameDir;
      lastAt = now;
      lastDirection = direction;
      accum += deltaPx;
      if (Math.abs(accum) >= WHEEL_THRESHOLD_PX) {
        const step: -1 | 1 = accum > 0 ? 1 : -1;
        accum = 0;
        lastStep = step;
        discreteSettle = singleDiscreteStep;
        settleStartedAt = now;
        settleUntil = now + (singleDiscreteStep ? WHEEL_DISCRETE_SETTLE_MS : WHEEL_SETTLE_MS);
        return step;
      }
      return 0;
    },
    reset() {
      accum = 0;
      lastAt = -Infinity;
      lastDirection = 0;
      settleUntil = -Infinity;
      lastStep = 0;
      discreteSettle = false;
      settleStartedAt = -Infinity;
    },
  };
}

export type HeaderWheelEvent = {
  deltaX: number;
  deltaY: number;
  deltaMode: number;
  preventDefault: () => void;
  stopPropagation: () => void;
};

export type WheelPageSwitchTracker = ReturnType<typeof createWheelPageSwitchTracker>;

export function handleHeaderWheelSwitch<Page extends string>(
  event: HeaderWheelEvent,
  options: {
    enabled: boolean;
    pages: readonly Page[];
    currentPage: Page;
    tracker: WheelPageSwitchTracker;
    now: number;
    devicePixelRatio?: number;
    onPageChange: (page: Page) => void;
    onStep?: (step: -1 | 1) => void;
  },
): boolean {
  const { enabled, pages, currentPage, tracker, now, devicePixelRatio = 1, onPageChange, onStep } = options;
  if (!enabled || pages.length <= 1) return false;
  event.stopPropagation();
  const step = tracker.feed(
    normalizeWheelDelta(event.deltaY, event.deltaX, event.deltaMode),
    now,
    event.deltaMode,
    devicePixelRatio,
  );
  if (step === 0) return false;
  const currentIndex = pages.indexOf(currentPage);
  if (currentIndex < 0) return false;
  const nextIndex = stepPageIndex(currentIndex, step, pages.length);
  if (nextIndex === currentIndex) return false;
  event.preventDefault();
  onStep?.(step);
  onPageChange(pages[nextIndex]);
  return true;
}

export type WheelModifierEvent = {
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
};

export type PanelWheelEvent = HeaderWheelEvent & WheelModifierEvent;

export function matchesWheelModifier(
  event: WheelModifierEvent,
  modifier: PanelWheelSwitchModifiers,
): boolean {
  if (modifier === "off") return false;
  if (modifier === "Alt") return event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey;
  if (modifier === "Ctrl") return (event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey;
  if (modifier === "Shift") return event.shiftKey && !event.altKey && !event.ctrlKey && !event.metaKey;
  return false;
}

export function handlePanelWheelSwitch<Page extends string>(
  event: PanelWheelEvent,
  options: {
    enabled: boolean;
    modifier: PanelWheelSwitchModifiers;
    pages: readonly Page[];
    currentPage: Page;
    tracker: WheelPageSwitchTracker;
    now: number;
    devicePixelRatio?: number;
    onPageChange: (page: Page) => void;
    onStep?: (step: -1 | 1) => void;
  },
): boolean {
  if (!options.enabled || !matchesWheelModifier(event, options.modifier)) return false;
  if (options.pages.length > 1 && options.pages.includes(options.currentPage)) {
    event.preventDefault();
  }
  return handleHeaderWheelSwitch(event, options);
}
