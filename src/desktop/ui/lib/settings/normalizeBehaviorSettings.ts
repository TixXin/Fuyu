import { clamp } from "../../utils/number.ts";
import { getColorSetting } from "../../utils/color.ts";
import { normalizeLyricsSettings } from "./lyricsSettings.ts";
import { normalizeCalendarSettings } from "./calendarSettings.ts";
import { normalizeGameModeApps } from "./gameModeApps.ts";
import { normalizeNotFullscreenApps } from "./notFullscreenApps.ts";
import { normalizeHoverPreviewSettings } from "./hoverPreviewSettings.ts";
import { normalizePeripheralBatterySettings } from "./peripheralBatterySettings.ts";
import { normalizeTodoProjects } from "../todo-projects/prefix.ts";
import { DEFAULT_PAGE_NEXT_SHORTCUT, DEFAULT_PAGE_PREVIOUS_SHORTCUT, normalizePageCycleShortcut, normalizePageDigitModifiers } from "./pageShortcuts.ts";
import { DEFAULT_SETTINGS, LEGACY_FALLBACKS, PANEL_WHEEL_SWITCH_MODIFIERS } from "./settingsDefaults.ts";
import {
  MAX_AUTO_TUCK_RETRACT_DELAY_MS, MAX_HOVER_COLLAPSE_DELAY_MS, MAX_HOVER_EXPAND_DELAY_MS, MAX_HOVER_SWITCH_DELAY_MS, MAX_IDLE_DIM_OPACITY, MAX_SHELF_ITEMS, MAX_SIDE_HEIGHT,
  MIN_AUTO_TUCK_RETRACT_DELAY_MS, MIN_HOVER_COLLAPSE_DELAY_MS, MIN_HOVER_EXPAND_DELAY_MS, MIN_HOVER_SWITCH_DELAY_MS, MIN_IDLE_DIM_OPACITY, MIN_SHELF_ITEMS, MIN_SIDE_HEIGHT,
  COLLAPSE_MODES, EXPAND_START_PAGES, JELLYFISH_STYLES, HOVER_HAPTIC_STRENGTHS, MESSAGE_BAR_CONTENTS, MESSAGE_NOTICES, MESSAGE_PANEL_SECONDS, POWER_MODES, SHELF_CLEANUP_DAYS, TUCK_HINT_COLORS, TUCK_HINT_STYLES, TUCK_STYLES, oneOf,
} from "./settingsLimits.ts";
import { PAGE_SWITCH_EFFECTS, PAGE_SWITCH_INDICATORS, PAGE_SWITCH_SPEEDS } from "../theme/pageSwitch.ts";
import { normalizeTuckScenes } from "./tuckMode.ts";
import { normalizeTuckedHoverDelay, normalizeTuckLip, TUCK_LIP_HEIGHT_RANGE, TUCK_LIP_WIDTH_RANGE } from "./tuckLip.ts";
import type { CollapseMode, IslandSettings, LegacyIslandSettings, PageCollapseModes } from "./types";

function chosenIslandLayerShortcut(settings: LegacyIslandSettings | null | undefined) {
  if (settings?.islandLayerShortcutChosen !== true || typeof settings.islandLayerShortcut !== "string") return "";
  return settings.islandLayerShortcut.trim();
}

function normalizeExpandStartPage(settings: LegacyIslandSettings | null | undefined) {
  const legacy = typeof settings?.rememberLastPage === "boolean"
    ? (settings.rememberLastPage ? "last" : "home")
    : DEFAULT_SETTINGS.expandStartPage;
  const expandStartPage = oneOf(EXPAND_START_PAGES, settings?.expandStartPage, legacy);
  const expandStartPageId = typeof settings?.expandStartPageId === "string" ? settings.expandStartPageId.trim() : "";
  return { expandStartPage, expandStartPageId, rememberLastPage: expandStartPage === "last" };
}

function normalizePageCollapseModes(raw: unknown): PageCollapseModes {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return {};
  const result: PageCollapseModes = {};
  let count = 0;
  for (const [key, value] of Object.entries(raw)) {
    const id = key.trim();
    if (!id || id.length > 80) continue;
    if (value === "leave" || value === "outside" || value === "manual") {
      result[id] = value;
      count += 1;
      if (count >= 64) break;
    }
  }
  return result;
}

function normalizeCollapseSettings(
  settings: LegacyIslandSettings | null | undefined,
  expandTrigger: IslandSettings["expandTrigger"],
  clickCollapseOnLeave: boolean,
) {
  const legacy: CollapseMode = expandTrigger === "hover" || clickCollapseOnLeave ? "leave" : "outside";
  const collapseMode = oneOf(COLLAPSE_MODES, settings?.collapseMode, legacy);
  return {
    collapseMode,
    pageCollapseModes: normalizePageCollapseModes(settings?.pageCollapseModes),
  };
}

export function normalizeBehaviorSettings(settings: LegacyIslandSettings | null | undefined) {
  const expandTrigger: IslandSettings["expandTrigger"] = settings?.expandTrigger === "hover" ? "hover" : settings?.expandTrigger === "preview" ? "preview" : settings?.expandTrigger === "edgePush" ? "edgePush" : "click";
  const clickCollapseOnLeave = settings?.clickCollapseOnLeave === true;
  return {
    idleDim: settings?.idleDim === true,
    idleDimSeconds: typeof settings?.idleDimSeconds === "number" && Number.isFinite(settings.idleDimSeconds)
      ? clamp(Math.round(settings.idleDimSeconds), 1, 3_600)
      : DEFAULT_SETTINGS.idleDimSeconds,
    idleDimOpacity: typeof settings?.idleDimOpacity === "number" && Number.isFinite(settings.idleDimOpacity)
      ? clamp(Math.round(settings.idleDimOpacity), MIN_IDLE_DIM_OPACITY, MAX_IDLE_DIM_OPACITY)
      : DEFAULT_SETTINGS.idleDimOpacity,
    showIdleTodoCount:
      typeof settings?.showIdleTodoCount === "boolean"
        ? settings.showIdleTodoCount
        : DEFAULT_SETTINGS.showIdleTodoCount,
    carryOverIncompleteTodos:
      typeof settings?.carryOverIncompleteTodos === "boolean"
        ? settings.carryOverIncompleteTodos
        : LEGACY_FALLBACKS.carryOverIncompleteTodos,
    enableTodoReorder:
      typeof settings?.enableTodoReorder === "boolean"
        ? settings.enableTodoReorder
        : DEFAULT_SETTINGS.enableTodoReorder,
    todoProjects: normalizeTodoProjects(settings?.todoProjects),
    rotateTodos: settings?.rotateTodos === true,
    todoRotationSeconds: typeof settings?.todoRotationSeconds === "number" && Number.isFinite(settings.todoRotationSeconds)
      ? clamp(Math.round(settings.todoRotationSeconds), 1, 3_600)
      : DEFAULT_SETTINGS.todoRotationSeconds,
    autoTuck: settings?.autoTuck === true,
    autoTuckSeconds: typeof settings?.autoTuckSeconds === "number" && Number.isFinite(settings.autoTuckSeconds)
      ? clamp(Math.round(settings.autoTuckSeconds), 1, 3_600)
      : LEGACY_FALLBACKS.autoTuckSeconds,
    autoTuckHoldTodo: settings?.autoTuckHoldTodo !== false,
    autoTuckHoldAgent: settings?.autoTuckHoldAgent !== false,
    autoTuckHoldMusic: settings?.autoTuckHoldMusic === true,
    musicWheelReverse: settings?.musicWheelReverse === true,
    autoTuckHoldMessages: settings?.autoTuckHoldMessages !== false,
    autoTuckRetract: settings?.autoTuckRetract !== false,
    autoTuckRetractDelayMs: typeof settings?.autoTuckRetractDelayMs === "number" && Number.isFinite(settings.autoTuckRetractDelayMs)
      ? clamp(Math.round(settings.autoTuckRetractDelayMs), MIN_AUTO_TUCK_RETRACT_DELAY_MS, MAX_AUTO_TUCK_RETRACT_DELAY_MS)
      : DEFAULT_SETTINGS.autoTuckRetractDelayMs,
    revealOnMessage: settings?.revealOnMessage !== false,
    messageNotice: oneOf(MESSAGE_NOTICES, settings?.messageNotice, LEGACY_FALLBACKS.messageNotice),
    messageBarContent: oneOf(MESSAGE_BAR_CONTENTS, settings?.messageBarContent, DEFAULT_SETTINGS.messageBarContent),
    messagePanelSeconds: oneOf(MESSAGE_PANEL_SECONDS, settings?.messagePanelSeconds, DEFAULT_SETTINGS.messagePanelSeconds),
    expandTrigger,
    previewAutoExpandMs: settings?.previewAutoExpandMs === 1000 || settings?.previewAutoExpandMs === 1500 || settings?.previewAutoExpandMs === 2500 ? settings.previewAutoExpandMs : 0,
    ...normalizeCollapseSettings(settings, expandTrigger, clickCollapseOnLeave),
    ...normalizeHoverPreviewSettings(settings),
    ...normalizePeripheralBatterySettings(settings),
    clickCollapseOnLeave,
    hoverExpandDelayMs: typeof settings?.hoverExpandDelayMs === "number" && Number.isFinite(settings.hoverExpandDelayMs)
      ? clamp(Math.round(settings.hoverExpandDelayMs), MIN_HOVER_EXPAND_DELAY_MS, MAX_HOVER_EXPAND_DELAY_MS)
      : LEGACY_FALLBACKS.hoverExpandDelayMs,
    hoverCollapseDelayMs: typeof settings?.hoverCollapseDelayMs === "number" && Number.isFinite(settings.hoverCollapseDelayMs)
      ? clamp(Math.round(settings.hoverCollapseDelayMs), MIN_HOVER_COLLAPSE_DELAY_MS, MAX_HOVER_COLLAPSE_DELAY_MS)
      : LEGACY_FALLBACKS.hoverCollapseDelayMs,
    hoverHaptic: settings?.hoverHaptic === true,
    hoverHapticStrength: oneOf(HOVER_HAPTIC_STRENGTHS, settings?.hoverHapticStrength, DEFAULT_SETTINGS.hoverHapticStrength),
    hoverSwitchPage: settings?.hoverSwitchPage === true,
    hoverSwitchDelayMs: typeof settings?.hoverSwitchDelayMs === "number" && Number.isFinite(settings.hoverSwitchDelayMs)
      ? clamp(Math.round(settings.hoverSwitchDelayMs), MIN_HOVER_SWITCH_DELAY_MS, MAX_HOVER_SWITCH_DELAY_MS)
      : DEFAULT_SETTINGS.hoverSwitchDelayMs,
    wheelSwitchPage: settings?.wheelSwitchPage === true,
    panelWheelSwitchModifiers: oneOf(PANEL_WHEEL_SWITCH_MODIFIERS, settings?.panelWheelSwitchModifiers, DEFAULT_SETTINGS.panelWheelSwitchModifiers),
    ...normalizeExpandStartPage(settings),
    fuyuTabIcon: settings?.fuyuTabIcon === true,
    minimizeAction: settings?.minimizeAction === "tuck" ? "tuck" : "tray",
    tuckedHoverAction: settings?.tuckedHoverAction === "expand" ? "expand" : "reveal",
    tuckStyle: oneOf(TUCK_STYLES, settings?.tuckStyle, DEFAULT_SETTINGS.tuckStyle),
    tuckLipHeight: normalizeTuckLip(settings?.tuckLipHeight, TUCK_LIP_HEIGHT_RANGE),
    tuckLipWidth: normalizeTuckLip(settings?.tuckLipWidth, TUCK_LIP_WIDTH_RANGE),
    tuckedHoverDelayMs: normalizeTuckedHoverDelay(settings?.tuckedHoverDelayMs),
    tuckHintStyle: oneOf(TUCK_HINT_STYLES, settings?.tuckHintStyle, DEFAULT_SETTINGS.tuckHintStyle),
    tuckHintColor: oneOf(TUCK_HINT_COLORS, settings?.tuckHintColor, DEFAULT_SETTINGS.tuckHintColor),
    tuckHintCustomColor: getColorSetting(settings?.tuckHintCustomColor, DEFAULT_SETTINGS.tuckHintCustomColor),
    tuckHintBreathe: settings?.tuckHintBreathe === true,
    pageDigitModifiers: normalizePageDigitModifiers(settings?.pageDigitModifiers),
    pageNextShortcut: normalizePageCycleShortcut(settings?.pageNextShortcut, DEFAULT_PAGE_NEXT_SHORTCUT),
    pagePreviousShortcut: normalizePageCycleShortcut(settings?.pagePreviousShortcut, DEFAULT_PAGE_PREVIOUS_SHORTCUT),
    islandLayerShortcut: chosenIslandLayerShortcut(settings),
    islandLayerShortcutChosen: settings?.islandLayerShortcutChosen === true,
    islandExpandShortcut: typeof settings?.islandExpandShortcut === "string" ? settings.islandExpandShortcut.trim() : "",
    todoEnabled: settings?.todoEnabled !== false,
    musicEnabled: settings?.musicEnabled !== false,
    agentStatusEnabled: settings?.agentStatusEnabled !== false,
    agentTitleEnabled: settings?.agentTitleEnabled !== false,
    agentTitleMode: settings?.agentTitleMode === "running" ? "running" : "changes",
    agentLightStyle: settings?.agentLightStyle === "dot" ? "dot" : "mark",
    jellyfishStyle: oneOf(JELLYFISH_STYLES, settings?.jellyfishStyle, DEFAULT_SETTINGS.jellyfishStyle),
    jellyfishNightDoze: settings?.jellyfishNightDoze === true,
    shelfEnabled: settings?.shelfEnabled !== false,
    translationEnabled: settings?.translationEnabled !== false,
    translationTarget: settings?.translationTarget === "island" ? "island" : "window",
    screenshotEnabled: settings?.screenshotEnabled === true,
    screenshotGuides: settings?.screenshotGuides !== false,
    shelfExpandOnDrop: settings?.shelfExpandOnDrop !== false,
    shelfAutoCleanupDays: oneOf(SHELF_CLEANUP_DAYS, settings?.shelfAutoCleanupDays, DEFAULT_SETTINGS.shelfAutoCleanupDays),
    shelfRemoveMissing: settings?.shelfRemoveMissing === true,
    shelfRemoveAfterDragOut: settings?.shelfRemoveAfterDragOut === true,
    shelfMaxItems: typeof settings?.shelfMaxItems === "number" && Number.isFinite(settings.shelfMaxItems)
      ? clamp(Math.round(settings.shelfMaxItems), MIN_SHELF_ITEMS, MAX_SHELF_ITEMS)
      : DEFAULT_SETTINGS.shelfMaxItems,
    shelfDoubleClick: settings?.shelfDoubleClick === "reveal" ? "reveal" : "open",
    shelfShowCount: settings?.shelfShowCount === true,
    sideMusicCover: settings?.sideMusicCover === true,
    taskbarLook: settings?.taskbarLook === "theme" ? "theme" : "transparent",
    sideHeightMode: settings?.sideHeightMode === "content" || settings?.sideHeightMode === "custom" ? settings.sideHeightMode : "panel",
    sideHeight: typeof settings?.sideHeight === "number" && Number.isFinite(settings.sideHeight)
      ? clamp(Math.round(settings.sideHeight), MIN_SIDE_HEIGHT, MAX_SIDE_HEIGHT)
      : DEFAULT_SETTINGS.sideHeight,
    deviceUseIndicator: settings?.deviceUseIndicator !== false,
    levelPopup: settings?.levelPopup !== false,
    deviceAlerts: settings?.deviceAlerts !== false,
    ...normalizeLyricsSettings(settings),
    ...normalizeCalendarSettings(settings),
    mailEnabled: settings?.mailEnabled !== false,
    gameDoNotDisturb: typeof settings?.gameDoNotDisturb === "boolean" ? settings.gameDoNotDisturb : DEFAULT_SETTINGS.gameDoNotDisturb,
    gameAutoTuck: typeof settings?.gameAutoTuck === "boolean" ? settings.gameAutoTuck : DEFAULT_SETTINGS.gameAutoTuck,
    maximizedAutoTuck: settings?.maximizedAutoTuck === true,
    browserAutoTuck: settings?.browserAutoTuck === true,
    appAutoTuck: settings?.appAutoTuck !== false,
    tuckScenesKept: normalizeTuckScenes(settings?.tuckScenesKept),
    gameModeApps: normalizeGameModeApps(settings?.gameModeApps),
    notFullscreenApps: normalizeNotFullscreenApps(settings?.notFullscreenApps),
    powerMode: oneOf(POWER_MODES, settings?.powerMode, DEFAULT_SETTINGS.powerMode),
    hoverTakesKeyboard: settings?.hoverTakesKeyboard === true,
    pageArrows: settings?.pageArrows !== false,
    pageArrowKeys: settings?.pageArrowKeys !== false,
    pageSwipe: settings?.pageSwipe !== false,
    pageSwitchPanel: oneOf(PAGE_SWITCH_EFFECTS, settings?.pageSwitchPanel, DEFAULT_SETTINGS.pageSwitchPanel),
    pageSwitchSettings: oneOf(PAGE_SWITCH_EFFECTS, settings?.pageSwitchSettings, DEFAULT_SETTINGS.pageSwitchSettings),
    pageSwitchIndicator: oneOf(PAGE_SWITCH_INDICATORS, settings?.pageSwitchIndicator, DEFAULT_SETTINGS.pageSwitchIndicator),
    pageSwitchSpeed: oneOf(PAGE_SWITCH_SPEEDS, settings?.pageSwitchSpeed, DEFAULT_SETTINGS.pageSwitchSpeed),
    pageSwitchDirectional: typeof settings?.pageSwitchDirectional === "boolean" ? settings.pageSwitchDirectional : DEFAULT_SETTINGS.pageSwitchDirectional,
  } satisfies Partial<IslandSettings>;
}
