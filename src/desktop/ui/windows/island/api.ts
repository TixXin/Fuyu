import { invoke, type Channel } from "@tauri-apps/api/core";
import { emit, listen, type EventCallback, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { HoverHapticStrength, IslandCornerShape, IslandMonitor, TuckStyle } from "../../lib/settings/types";
import type { IslandPosition } from "./storage";
import type { IslandMode, NativeGlassState } from "./types";
import { ISLAND_GLASS_STATUS_EVENT, ISLAND_GLASS_STATUS_REQUEST_EVENT, type GlassFallbackReason, type IslandGlassStatus } from "./glassStatus";
import { listenIslandEntry } from "../../lib/island-entry/api.ts";
import type { IslandStageAlign } from "./stageAlign.ts";
export type { IslandStageAlign } from "./stageAlign.ts";

export const TOP_ATTACHMENT_CHANGED_EVENT = "island-top-attachment-changed";
export const getIslandTopAttachment = (): Promise<boolean> => invoke<boolean>("get_island_top_attachment");
export const listenIslandTopAttachment = (handler: (attached: boolean) => void): Promise<UnlistenFn> =>
  listen<boolean>(TOP_ATTACHMENT_CHANGED_EVENT, ({ payload }) => handler(payload));

export const TOP_TUCK_CLIPPED_CHANGED_EVENT = "island-top-tuck-clipped-changed";
export const getIslandTopTuckClipped = (): Promise<boolean> => invoke<boolean>("get_island_top_tuck_clipped");
export const listenIslandTopTuckClipped = (handler: (clipped: boolean) => void): Promise<UnlistenFn> =>
  listen<boolean>(TOP_TUCK_CLIPPED_CHANGED_EVENT, ({ payload }) => handler(payload));

export const BOTTOM_TUCK_CLIPPED_CHANGED_EVENT = "island-bottom-tuck-clipped-changed";
export const getIslandBottomTuckClipped = (): Promise<boolean> => invoke<boolean>("get_island_bottom_tuck_clipped");
export const listenIslandBottomTuckClipped = (handler: (clipped: boolean) => void): Promise<UnlistenFn> =>
  listen<boolean>(BOTTOM_TUCK_CLIPPED_CHANGED_EVENT, ({ payload }) => handler(payload));

export const STAGE_ALIGN_CHANGED_EVENT = "island-stage-align-changed";
export const getIslandStageAlign = (): Promise<IslandStageAlign> => invoke<IslandStageAlign>("get_island_stage_align");
export const listenIslandStageAlign = (handler: (align: IslandStageAlign) => void): Promise<UnlistenFn> =>
  listen<IslandStageAlign>(STAGE_ALIGN_CHANGED_EVENT, ({ payload }) => handler(payload));

export type IslandNotch = { width: number; height: number; simulated?: boolean };

export const ISLAND_NOTCH_CHANGED_EVENT = "island-notch-changed";

export function getIslandNotch(): Promise<IslandNotch | null> {
  return invoke<IslandNotch | null>("get_island_notch");
}

export function setIslandNotchDrop(drop: boolean) {
  return invoke<void>("set_island_notch_drop", { drop });
}

export function listenIslandNotch(handler: (notch: IslandNotch | null) => void): Promise<UnlistenFn> {
  return listen<IslandNotch | null>(ISLAND_NOTCH_CHANGED_EVENT, ({ payload }) => handler(payload));
}

export type IslandSpaceSwitch = { direction: "left" | "right" | null; desktop: number | null; desktops: number };

export const ISLAND_SPACE_SWITCHED_EVENT = "island-space-switched";

export const listenIslandSpaceSwitch = (handler: (switched: IslandSpaceSwitch) => void): Promise<UnlistenFn> =>
  listen<IslandSpaceSwitch>(ISLAND_SPACE_SWITCHED_EVENT, ({ payload }) => handler(payload));

export type AutoForm = "notch" | "top";

export const ISLAND_AUTO_FORM_CHANGED_EVENT = "island-auto-form-changed";

export function getIslandAutoForm(): Promise<AutoForm | null> {
  return invoke<AutoForm | null>("get_island_auto_form");
}

export function listenIslandAutoForm(handler: (form: AutoForm | null) => void): Promise<UnlistenFn> {
  return listen<AutoForm | null>(ISLAND_AUTO_FORM_CHANGED_EVENT, ({ payload }) => handler(payload));
}

export type IslandEdge = "top" | "left" | "right" | "bottom";

export const ISLAND_EDGE_CHANGED_EVENT = "island-edge-changed";

export function getIslandEdge(): Promise<IslandEdge | null> {
  return invoke<IslandEdge | null>("get_island_edge");
}

export function listenIslandEdge(
  handler: (edge: IslandEdge | null) => void,
): Promise<UnlistenFn> {
  return listen<IslandEdge | null>(ISLAND_EDGE_CHANGED_EVENT, ({ payload }) => handler(payload));
}

export const ISLAND_HOVER_CHANGED_EVENT = "island-hover-changed";
export const listenIslandHover = (handler: (inside: boolean) => void): Promise<UnlistenFn> =>
  listen<boolean>(ISLAND_HOVER_CHANGED_EVENT, ({ payload }) => handler(payload));

export const ISLAND_EDGE_PUSH_EVENT = "island-edge-push";
export const listenIslandEdgePush = (handler: () => void): Promise<UnlistenFn> =>
  listen(ISLAND_EDGE_PUSH_EVENT, () => handler());

export const ISLAND_REVEAL_REQUESTED_EVENT = "island-reveal-requested";

export function listenIslandRevealRequested(handler: () => void): Promise<UnlistenFn> {
  return listen(ISLAND_REVEAL_REQUESTED_EVENT, () => handler());
}

export const ISLAND_DIM_WAKE_EVENT = "island-dim-wake";

export function listenIslandDimWake(handler: () => void): Promise<UnlistenFn> {
  return listen(ISLAND_DIM_WAKE_EVENT, () => handler());
}

const ISLAND_HIDE_HINTS_EVENT = "island-hide-hints";

export function listenIslandHideHints(handler: () => void): Promise<UnlistenFn> {
  return listen(ISLAND_HIDE_HINTS_EVENT, () => handler());
}

export const ISLAND_HOLD_CHANGED_EVENT = "island-hold-changed";

export function listenIslandHold(handler: (held: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>(ISLAND_HOLD_CHANGED_EVENT, ({ payload }) => handler(payload));
}

const ISLAND_RESIZE_EVENT = "island-resize";

export type IslandResizeDelta = { width: number; height: number; collapsed: boolean; done: boolean };

export type IslandResizeReach = { width: number; height: number };

export function startIslandResize(widthSign: -1 | 0 | 1, height: boolean, reach?: IslandResizeReach): Promise<void> {
  return invoke("start_island_resize", { widthSign, height, reach: reach ?? null });
}

export function listenIslandResize(handler: (delta: IslandResizeDelta) => void): Promise<UnlistenFn> {
  return listen<IslandResizeDelta>(ISLAND_RESIZE_EVENT, ({ payload }) => handler(payload));
}

export const ISLAND_POSITION_CHANGED_EVENT = "island-position-changed";

export type IslandLayout = { collapsedScale: number; expandedScale: number; marginY: number; underMenuBar: boolean; fitNotch: boolean; autoForm: boolean; animate?: boolean; dragGrid?: boolean; tuckStyle?: TuckStyle; tuckLipHeight?: number; tuckLipWidth?: number };

export type IslandGlassFrame = {
  left: number;
  top: number;
  width: number;
  height: number;
  topRadius: number;
  bottomRadius: number;
  filletRadius: number;
  activeTransition?: boolean;
};

export type NativeIslandMode = IslandMode | "preview";

export type IslandInteraction = {
  mode: NativeIslandMode;
  collapsedScale: number;
  expandedScale: number;
  marginY: number;
  expandedHeight: number;
  expandedWidth: number;
  widestWidth?: number;
  collapsedWidth: number;
  customPosition: IslandPosition | null;
  isTucked: boolean;
  animatePosition: boolean;
  glassEnabled: boolean;
  glassIntensity: number;
  glassTint: string;
  glassBackdrop?: string;
  topFilletRadius?: number;
  glassFrame?: IslandGlassFrame | null;
  cornerRadius: number;
  cornerShape: IslandCornerShape;
  monitorFollow: IslandMonitor;
  tuckStyle?: TuckStyle;
  tuckLipHeight?: number;
  tuckLipWidth?: number;
  isDimmed?: boolean;
  gamePassthrough?: boolean;
  collapsedHeight?: number;
  previewWidth?: number;
  previewHeight?: number;
  notchRingExtra?: number;
  glassHidden?: boolean;
  motionSpeed?: number;
  hoverHaptic?: boolean;
  hoverHapticStrength?: HoverHapticStrength;
  indicatorSlim?: boolean;
};

export function setIslandLayout(layout: IslandLayout) {
  return invoke("set_island_layout", { layout });
}

export function setIslandInteraction(interaction: IslandInteraction) {
  return invoke<NativeGlassState>("set_island_interaction", interaction);
}

export function syncIslandGlassFrame(frame: IslandGlassFrame) {
  return invoke<void>("sync_island_glass_frame", { frame });
}

export type GlassCaptureStart = { started: boolean; reason: GlassFallbackReason | null };

export function startGlassCapture(onFrame: Channel<ArrayBuffer | number[]>, blur: number, saturation: number) {
  return invoke<GlassCaptureStart>("start_glass_capture", { onFrame, blur, saturation });
}

export function setGlassCaptureOptions(blur: number, saturation: number) {
  return invoke<void>("set_glass_capture_options", { blur, saturation });
}

export function stopGlassCapture() {
  return invoke<void>("stop_glass_capture");
}

export function emitIslandGlassStatus(status: IslandGlassStatus) {
  return emit(ISLAND_GLASS_STATUS_EVENT, status);
}

export function listenIslandGlassStatusRequest(handler: () => void): Promise<UnlistenFn> {
  return listen(ISLAND_GLASS_STATUS_REQUEST_EVENT, () => handler());
}

export function showReadyIsland() {
  return invoke("show_ready_island");
}

export function islandWindowVisible() {
  return getCurrentWindow().isVisible();
}

export function minimizeIsland() {
  return invoke("minimize_island");
}

export function takeIslandHoverFocus() {
  return invoke<boolean>("take_island_hover_focus");
}

export function takeIslandClickFocus() {
  return invoke<boolean>("take_island_click_focus");
}

export function releaseIslandHoverFocus() {
  return invoke<boolean>("release_island_hover_focus");
}

export function islandIsForeground() {
  return invoke<boolean>("island_is_foreground");
}

export function listenIslandFocus(handler: (focused: boolean) => void): Promise<UnlistenFn> {
  return getCurrentWindow().onFocusChanged(({ payload }) => handler(payload));
}

export const FOREGROUND_FULLSCREEN_CHANGED_EVENT = "foreground-fullscreen-changed";

export type ForegroundFullscreen = {
  active: boolean;
  onIslandMonitor: boolean;
};

export function getForegroundFullscreen() {
  return invoke<ForegroundFullscreen>("get_foreground_fullscreen");
}

export function listenForegroundFullscreen(handler: (state: ForegroundFullscreen) => void): Promise<UnlistenFn> {
  return listen<ForegroundFullscreen>(FOREGROUND_FULLSCREEN_CHANGED_EVENT, ({ payload }) => handler(payload));
}

export const FOREGROUND_APP_CHANGED_EVENT = "foreground-app-changed";

export type ForegroundApp = { process: string; name: string; onIslandMonitor: boolean; maximized: boolean; isBrowser: boolean };

export function getForegroundApp() {
  return invoke<ForegroundApp | null>("get_foreground_app");
}

export function listenForegroundApp(handler: (app: ForegroundApp | null) => void): Promise<UnlistenFn> {
  return listen<ForegroundApp | null>(FOREGROUND_APP_CHANGED_EVENT, ({ payload }) => handler(payload));
}

export function startIslandTaskbarDrag() {
  return invoke<void>("start_island_taskbar_drag");
}

export function endIslandTaskbarDrag() {
  return invoke<void>("end_island_taskbar_drag");
}

export function startIslandDrag() {
  return invoke<boolean>("start_island_drag");
}

export function resetIslandPosition() {
  return invoke("reset_island_position");
}

export function listenIslandPositionChanged(handler: EventCallback<IslandPosition>) {
  return listen<IslandPosition>(ISLAND_POSITION_CHANGED_EVENT, handler);
}

export const ISLAND_POSITION_CLEARED_EVENT = "island-position-cleared";

export function listenIslandPositionCleared(handler: EventCallback<null>) {
  return listen<null>(ISLAND_POSITION_CLEARED_EVENT, handler);
}

export const OUTSIDE_CLICK_EVENT = "island-outside-click";

export function setIslandOutsideClickWatch(watch: boolean) {
  return invoke<void>("set_island_outside_click_watch", { watch });
}

export function listenIslandOutsideClick(handler: () => void) {
  return listen<null>(OUTSIDE_CLICK_EVENT, () => handler());
}

export function setTrayLanguage(locale: string) {
  return invoke<void>("set_tray_language", { locale });
}

export function setTrayMark(alpha: number[] | null) {
  return invoke<void>("set_tray_mark", { alpha });
}

export type IslandBannerRect = { x: number; y: number; width: number; height: number };

let activeBannerRect: IslandBannerRect | null = null;
let activeSideBubbleRect: IslandBannerRect | null = null;
const bannerPresenceListeners = new Set<(active: boolean) => void>();

function notifyBannerPresence() {
  const active = activeBannerRect !== null || activeSideBubbleRect !== null;
  bannerPresenceListeners.forEach((listener) => listener(active));
}

export function hasActiveIslandBanner(): boolean {
  return activeBannerRect !== null || activeSideBubbleRect !== null;
}

export function subscribeIslandBannerPresence(listener: (active: boolean) => void): () => void {
  bannerPresenceListeners.add(listener);
  return () => {
    bannerPresenceListeners.delete(listener);
  };
}

export function setIslandBannerRect(rect: IslandBannerRect | null) {
  activeBannerRect = rect;
  notifyBannerPresence();
  return invoke<void>("set_island_banner_rect", { rect });
}

export const ISLAND_BANNER_HOVER_CHANGED_EVENT = "island-banner-hover-changed";

export function listenIslandBannerHover(handler: (inside: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>(ISLAND_BANNER_HOVER_CHANGED_EVENT, ({ payload }) => handler(payload));
}

export const ISLAND_DRAG_EDGE_HINT_EVENT = "island-drag-edge-hint";

export type DragEdgeHint = { edge: IslandEdge; offset: number };

export function setIslandSideColumn(height: number) {
  return invoke<void>("set_island_side_column", { height });
}

export function setIslandSideBubbleRect(rect: IslandBannerRect | null) {
  activeSideBubbleRect = rect;
  notifyBannerPresence();
  return invoke<void>("set_island_side_bubble_rect", { rect });
}

export function setIslandOverflowRect(rect: IslandBannerRect | null) {
  return invoke<void>("set_island_overflow_rect", { rect });
}

export function listenIslandDragEdgeHint(handler: (hint: DragEdgeHint | null) => void): Promise<UnlistenFn> {
  return listen<DragEdgeHint | null>(ISLAND_DRAG_EDGE_HINT_EVENT, ({ payload }) => handler(payload));
}

export const TRAY_MENU_OPEN_PAGE_EVENT = "tray-menu-open-page";

export function listenTrayMenuOpenPage(handler: (page: string) => void) {
  return listenIslandEntry<string>(TRAY_MENU_OPEN_PAGE_EVENT, handler);
}

export type IslandMenuAction = { action: "toggle" | "arrange" | "resize" | "theme" | "settings" | "command"; id: string | null };

export function openIslandMenu(rows: { id: string; name: string; shown: boolean; command?: boolean }[], bounds: { left: number; top: number; width: number; height: number }) {
  return invoke("island_menu_open", { rows, bounds });
}

export function closeIslandMenu() {
  return invoke<void>("island_menu_close");
}

export function setTrayMenuCommands(commands: { id: string; name: string }[]) {
  return invoke("tray_menu_set_commands", { commands });
}


export function listenIslandMenuAction(handler: (payload: IslandMenuAction) => void) {
  return listenIslandEntry<IslandMenuAction>("island-menu-action", handler);
}
