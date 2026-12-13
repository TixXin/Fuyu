import { readJson, writeJson } from "../storage.ts";
import {
  normalizeCollapsedGestureBinding,
  normalizeCollapsedGestureBindings,
  type CollapsedGestureBinding,
  type CollapsedGestureBindings,
  type CollapsedGestureSlot,
} from "./types.ts";

export const COLLAPSED_GESTURES_KEY = "fuyu-collapsed-gestures";

export function loadCollapsedGestures(): CollapsedGestureBindings {
  return normalizeCollapsedGestureBindings(readJson(COLLAPSED_GESTURES_KEY));
}

export function saveCollapsedGestures(bindings: CollapsedGestureBindings): CollapsedGestureBindings {
  const normalized = normalizeCollapsedGestureBindings(bindings);
  writeJson(COLLAPSED_GESTURES_KEY, normalized);
  return normalized;
}

export function updateCollapsedGesture(
  slot: CollapsedGestureSlot,
  binding: CollapsedGestureBinding,
): CollapsedGestureBindings {
  const current = loadCollapsedGestures();
  const next: CollapsedGestureBindings = {
    ...current,
    [slot]: normalizeCollapsedGestureBinding(binding),
  };
  writeJson(COLLAPSED_GESTURES_KEY, next);
  return next;
}
