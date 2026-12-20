import { emit, listen } from "@tauri-apps/api/event";
import type { ClipboardPopupPassiveClick } from "./passiveClick";

const CLIPBOARD_POPUP_FIRST_FRAME_EVENT = "clipboard-popup-first-frame";
const CLIPBOARD_POPUP_PASSIVE_CLICK_EVENT = "clipboard-popup-passive-click";

export type ClipboardPopupFirstFrame = { sinceOpenedMs: number };

export function reportClipboardPopupFirstFrame(frame: ClipboardPopupFirstFrame) {
  return emit(CLIPBOARD_POPUP_FIRST_FRAME_EVENT, frame);
}

export function listenClipboardPopupPassiveClick(handler: (click: ClipboardPopupPassiveClick) => void) {
  return listen<ClipboardPopupPassiveClick>(CLIPBOARD_POPUP_PASSIVE_CLICK_EVENT, ({ payload }) => {
    if (payload) handler(payload);
  });
}
