import { invoke } from "@tauri-apps/api/core";
import type { EventCallback } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { rawBytes, type SaveTarget } from "../api";
import type { OcrWord } from "../redact";
import { beautifyRequest, type BeautifyStyle } from "../beautify";

export const PIN_ASSIGNED_EVENT = "screenshot-pin-assigned";

export type PinInfo = { width: number; height: number; opacity?: number };

export type PinTurn = "left" | "right" | "flipX" | "flipY";

export function getPinInfo() {
  return invoke<PinInfo | null>("screenshot_pin_info");
}

export function listenPinAssigned(handler: EventCallback<PinInfo>) {
  return getCurrentWebviewWindow().listen<PinInfo>(PIN_ASSIGNED_EVENT, handler);
}

export function getPinImage() {
  return invoke<ArrayBuffer>("screenshot_pin_image");
}

export function pinReady() {
  return invoke<void>("screenshot_pin_ready");
}

export function zoomPin(scale: number, anchor: { x: number; y: number }) {
  return invoke<void>("screenshot_pin_zoom", { scale, anchorX: anchor.x, anchorY: anchor.y });
}

export function setPinClickThrough(through: boolean) {
  return invoke<void>("screenshot_pin_click_through", { through });
}

export function copyPin() {
  return invoke<void>("screenshot_pin_copy");
}

export function savePin(target: SaveTarget) {
  return invoke<string>("screenshot_pin_save", { folder: target.folder ?? null, folderName: target.folderName, format: target.format ?? null, fileName: target.fileName ?? null });
}

export function closePin() {
  return invoke<void>("screenshot_pin_close");
}

export function togglePins() {
  return invoke<void>("screenshot_pins_toggle");
}

export function closeAllPins() {
  return invoke<void>("screenshot_pins_close_all");
}

export function turnPin(turn: PinTurn) {
  return invoke<void>("screenshot_pin_turn", { turn });
}

export function collapsePin(collapsed: boolean) {
  return invoke<void>("screenshot_pin_collapse", { collapsed });
}

export function reservePinSpace(width: number, height: number) {
  return invoke<void>("screenshot_pin_reserve", { width, height });
}

export function replacePin(image: ImageData) {
  return invoke<void>("screenshot_pin_replace", rawBytes(image), { headers: { "x-width": String(image.width), "x-height": String(image.height) } });
}

export function setPinOpacity(opacity: number) {
  return invoke<void>("screenshot_pin_opacity", { opacity });
}

export function readPinText() {
  return invoke<string>("screenshot_pin_text");
}

export function readPinWords() {
  return invoke<OcrWord[][]>("screenshot_pin_words");
}

export function beautifyPin(style: BeautifyStyle) {
  return invoke<void>("screenshot_pin_beautify", { style: beautifyRequest(style) });
}

export function rememberPins(enabled: boolean) {
  return invoke<void>("screenshot_pins_remember", { enabled });
}
