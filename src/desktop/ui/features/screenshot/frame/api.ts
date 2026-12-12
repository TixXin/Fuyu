import { invoke } from "@tauri-apps/api/core";
import type { ScreenshotSession } from "../api";
import { isMacOS } from "../../../lib/platform";
import { createFramePrefetcher } from "../framePrefetch";
import { assembleFrame } from "./assembleFrame";

export function getScreenshotSession() {
  return invoke<ScreenshotSession | null>("screenshot_session");
}

export function getScreenshotFrame() {
  if (!isMacOS) return invoke<ArrayBuffer>("screenshot_frame");
  return assembleFrame((part) => invoke<ArrayBuffer>("screenshot_frame", { part }), getScreenshotSession);
}

const framePrefetcher = createFramePrefetcher<ScreenshotSession>({
  getSession: getScreenshotSession,
  getFrame: getScreenshotFrame,
});

export function prefetchScreenshot() {
  framePrefetcher.prefetch();
}

export function resetPrefetchedScreenshot() {
  framePrefetcher.reset();
}

export function peekReadySession() {
  return framePrefetcher.peekSession();
}

export function peekReadyFrame(id: number, width: number, height: number) {
  return framePrefetcher.peekFrame(id, width, height);
}

export function fetchScreenshotSession() {
  return framePrefetcher.fetchSession();
}

export function fetchScreenshotFrame(id: number, width: number, height: number) {
  return framePrefetcher.fetchFrame(id, width, height);
}
