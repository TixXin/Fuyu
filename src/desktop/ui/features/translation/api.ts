import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import { listenIslandEntry } from "../../lib/island-entry/api.ts";

export const TRANSLATION_WINDOW_OPENED_EVENT = "translation-window-opened";
export const TRANSLATION_SELECTION_EVENT = "translation-selection";
export const TRANSLATION_SELECTION_BLOCKED_EVENT = "translation-selection-blocked";
export const TRANSLATION_ISLAND_SHORTCUT_EVENT = "translation-island-shortcut";

export function setTranslationTarget(island: boolean) {
  return invoke("set_translation_target", { island });
}

export function setTranslationShortcut(shortcut: string) {
  return invoke<string>("set_translation_shortcut", { shortcut });
}

export function setTranslationSelectionShortcut(shortcut: string) {
  return invoke<string>("set_translation_selection_shortcut", { shortcut });
}

export function readTranslationClipboard(automatic: boolean) {
  return invoke<string | null>("read_translation_clipboard", { automatic });
}

export function copyTranslationResult(text: string) {
  return invoke("copy_translation_result", { text });
}

export function hideTranslationWindow() {
  return invoke("hide_translation_window");
}

export function listenTranslationWindowOpened(handler: EventCallback<unknown>) {
  return listen(TRANSLATION_WINDOW_OPENED_EVENT, handler);
}

export function toggleTranslationWindow() {
  return invoke("toggle_translation_window");
}

export function presentTranslationWindow() {
  return invoke("present_translation_window");
}

export function listenTranslationSelection(handler: EventCallback<string>) {
  return listen<string>(TRANSLATION_SELECTION_EVENT, handler);
}

export type SelectionBlockedReason = "elevated" | "unsaved";

export function listenTranslationSelectionBlocked(handler: (reason: SelectionBlockedReason) => void) {
  return listen<SelectionBlockedReason | null>(TRANSLATION_SELECTION_BLOCKED_EVENT, (event) => handler(event.payload ?? "elevated"));
}

export function listenTranslationIslandShortcut(handler: () => void) {
  return listenIslandEntry(TRANSLATION_ISLAND_SHORTCUT_EVENT, () => handler());
}
