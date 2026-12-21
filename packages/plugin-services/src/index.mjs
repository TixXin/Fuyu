import { hostValue } from "./hostFallback.mjs";
import { accountsV1, REFRESH_BEFORE_SECONDS, SIGN_IN_TIMEOUT_SECONDS } from "./services/accounts.mjs";
import { actionsV1 } from "./services/actions.mjs";
import { agentsV1 } from "./services/agents.mjs";
import {
  APPEARANCE_MODES,
  appearanceV1,
  ISLAND_FORMS,
  JELLYFISH_STYLES,
  MASCOT_MOODS,
  RESOLVED_THEMES,
  THEME_MODES,
} from "./services/appearance.mjs";
import { agentsControlV1 } from "./services/agentsControl.mjs";
import { agentsTranscriptV1 } from "./services/agentsTranscript.mjs";
import { aiV1 } from "./services/ai.mjs";
import { approvalsV1 } from "./services/approvals.mjs";
import { askV1 } from "./services/ask.mjs";
import { BIOMETRICS_TIMEOUT_SECONDS, biometricsV1 } from "./services/biometrics.mjs";
import { calendarV1 } from "./services/calendar.mjs";
import { CAPTURE_FORMATS, CAPTURE_MAX_RECT_SIDE, CAPTURE_MAX_WIDTH, CAPTURE_MIN_WIDTH, captureV1 } from "./services/capture.mjs";
import { clipboardV1 } from "./services/clipboard.mjs";
import { clipboardActionsV1 } from "./services/clipboardActions.mjs";
import { commandsV1 } from "./services/commands.mjs";
import { COMPUTER_CONTROL_ACTIONS, COMPUTER_CONTROL_ERROR_CODES, computerControlV1 } from "./services/computerControl.mjs";
import { DESKTOP_CANVAS_MEDIA_MODES, desktopCanvasV1 } from "./services/desktopCanvas.mjs";
import { DRAG_MAX_PATHS, dragV1 } from "./services/drag.mjs";
import { INPUT_KEYS, INPUT_MAX_TEXT, INPUT_MODIFIERS, inputV1 } from "./services/input.mjs";
import { INTENTS_MAX_INLINE_BYTES, INTENTS_MAX_PATHS, SEMANTIC_PAYLOAD_TYPES, intentsV1 } from "./services/intents.mjs";
import {
  ISLAND_SURFACE_ACTION_ICONS,
  ISLAND_SURFACE_ATTENTION_MAX,
  ISLAND_SURFACE_ATTENTION_WINDOW_MS,
  ISLAND_SURFACE_BANNER_ACTION_TONES,
  ISLAND_SURFACE_BANNER_GROWS,
  ISLAND_SURFACE_BUILTIN_HOVER_CATEGORIES,
  ISLAND_SURFACE_DEBOUNCE_MS,
  ISLAND_SURFACE_DEFAULT_BANNER_TTL_MS,
  ISLAND_SURFACE_DEFAULT_ELEVATED_LINE_TTL_MS,
  ISLAND_SURFACE_DEFAULT_GLOW_TTL_MS,
  ISLAND_SURFACE_DEFAULT_HOLD_TTL_MS,
  ISLAND_SURFACE_DEFAULT_LINE_TTL_MS,
  ISLAND_SURFACE_DEFAULT_PAGE_REQUEST_TTL_MS,
  ISLAND_SURFACE_DEFAULT_PROGRESS_TTL_MS,
  ISLAND_SURFACE_DEFAULT_STATUS_TTL_MS,
  ISLAND_SURFACE_DEFAULT_URGENT_HOVER_CARD_TTL_MS,
  ISLAND_SURFACE_DEFAULT_WINGS_TTL_MS,
  ISLAND_SURFACE_DISMISS_DEMOTE_THRESHOLD,
  ISLAND_SURFACE_FORBIDDEN_INTERRUPT_ICONS,
  ISLAND_SURFACE_GLOW_LANE_RANGE,
  ISLAND_SURFACE_GLOW_PRIORITY,
  ISLAND_SURFACE_GLOW_TONES,
  ISLAND_SURFACE_HOLD_COOLDOWN_MS,
  ISLAND_SURFACE_HOVER_CATEGORIES,
  ISLAND_SURFACE_KINDS,
  ISLAND_SURFACE_LANES,
  ISLAND_SURFACE_LANE_RANGE,
  ISLAND_SURFACE_LEVELS,
  ISLAND_SURFACE_LINE_PRIORITY,
  ISLAND_SURFACE_MAX_BADGE,
  ISLAND_SURFACE_MAX_BANNER_ACTIONS,
  ISLAND_SURFACE_MAX_BANNER_TTL_MS,
  ISLAND_SURFACE_MAX_HOLD_CONTINUOUS_MS,
  ISLAND_SURFACE_MAX_HOLD_MS,
  ISLAND_SURFACE_MAX_HOLD_TTL_MS,
  ISLAND_SURFACE_MAX_LABEL,
  ISLAND_SURFACE_MAX_PAGE_REQUEST_TTL_MS,
  ISLAND_SURFACE_MAX_SEGMENTS,
  ISLAND_SURFACE_MAX_STATUS_TTL_MS,
  ISLAND_SURFACE_MAX_SUBTITLE,
  ISLAND_SURFACE_MAX_TEXT,
  ISLAND_SURFACE_MAX_TITLE,
  ISLAND_SURFACE_MAX_WINGS_TTL_MS,
  ISLAND_SURFACE_REVEAL_COOLDOWN_MS,
  ISLAND_SURFACE_SEGMENT_KINDS,
  ISLAND_SURFACE_STATUS_CHANGE_COOLDOWN_MS,
  ISLAND_SURFACE_STATUS_STATES,
  ISLAND_SURFACE_WINGS_COOLDOWN_MS,
  islandSurfaceV1,
} from "./services/islandSurface.mjs";
import { MCP_CLIENT_ERROR_CODES, mcpClientV1 } from "./services/mcpClient.mjs";
import { fileShelfV1 } from "./services/fileShelf.mjs";
import { fuyuCountdownV1 } from "./services/fuyuCountdown.mjs";
import { fuyuMobileV1, MOBILE_CARD_KINDS } from "./services/fuyuMobile.mjs";
import { fuyuPomodoroV1 } from "./services/fuyuPomodoro.mjs";
import { fuyuStockV1 } from "./services/fuyuStock.mjs";
import { fuyuWeatherV1 } from "./services/fuyuWeather.mjs";
import { fuyuWorldClockV1 } from "./services/fuyuWorldClock.mjs";
import { lyricsV1 } from "./services/lyrics.mjs";
import { MACOS_WIDGET_DEFAULT_CARD_ID, macosWidgetsV1 } from "./services/macosWidgets.mjs";
import { marketV1 } from "./services/market.mjs";
import { mediaV1 } from "./services/media.mjs";
import { messagesV1 } from "./services/messages.mjs";
import { MOBILE_GATEWAY_PLUGIN, MOBILE_SURFACE_LEVELS, mobileGrantsV1 } from "./services/mobileGrants.mjs";
import { OCR_MAX_INPUT_BYTES, ocrV1 } from "./services/ocr.mjs";
import { pluginConfigV1 } from "./services/pluginConfig.mjs";
import { pluginStorageV1 } from "./services/pluginStorage.mjs";
import { pluginWindowsV1 } from "./services/pluginWindows.mjs";
import { POINTER_MONITOR_SCOPES, pointerMonitorV1 } from "./services/pointerMonitor.mjs";
import { remindersV1 } from "./services/reminders.mjs";
import { screenshotActionsV1 } from "./services/screenshotActions.mjs";
import { searchV1 } from "./services/search.mjs";
import { SETTINGS_KV_KEYS, settingsKvV1 } from "./services/settingsKv.mjs";
import { SYSTEM_CONTROL_SCOPES, SYSTEM_CONTROL_WRITE_METHODS, SYSTEM_POWER_ACTIONS, systemControlV1 } from "./services/systemControl.mjs";
import { IDLE_AFTER_SECONDS, SYSTEM_CONTEXT_EVENTS, systemContextV1 } from "./services/systemContext.mjs";
import { secretsV1 } from "./services/secrets.mjs";
import { SOUND_EVENTS, SOUND_MIN_INTERVAL_MS, soundV1 } from "./services/sound.mjs";
import { textActionsV1 } from "./services/textActions.mjs";
import { timersV1 } from "./services/timers.mjs";
import { todosV1 } from "./services/todos.mjs";
import { translatorV1 } from "./services/translator.mjs";
import { NOTIFICATION_MAX_ACTIONS, notificationsV1 } from "./services/notifications.mjs";
import {
  DESKTOP_WIDGET_ANCHORS,
  DESKTOP_WIDGET_CHANGE_KINDS,
  DESKTOP_WIDGET_CHROMES,
  DESKTOP_WIDGET_SIZES,
  DESKTOP_WIDGETS_MAX_PER_PLUGIN,
  fuyuDesktopWidgetsV1,
} from "./services/desktopWidgets.mjs";
import { SELECTION_MAX_LENGTH, SELECTION_SOURCES, selectionV1 } from "./services/selection.mjs";
import { SNAP_LAYOUTS, WINDOWS_MANAGE_SCOPES, WINDOWS_MANAGE_WRITE_METHODS, windowsManageV1 } from "./services/windowsManage.mjs";

export { DEFAULT_TIMEOUT_MS, MEMBER_NAME, SERVICE_NAME, defineService, isServiceDefinition } from "./define.mjs";
export {
  accountsV1,
  REFRESH_BEFORE_SECONDS,
  SIGN_IN_TIMEOUT_SECONDS,
  actionsV1,
  agentsV1,
  agentsControlV1,
  agentsTranscriptV1,
  aiV1,
  appearanceV1,
  APPEARANCE_MODES,
  ISLAND_FORMS,
  JELLYFISH_STYLES,
  MASCOT_MOODS,
  RESOLVED_THEMES,
  THEME_MODES,
  approvalsV1,
  askV1,
  biometricsV1,
  BIOMETRICS_TIMEOUT_SECONDS,
  calendarV1,
  captureV1,
  CAPTURE_FORMATS,
  CAPTURE_MAX_RECT_SIDE,
  CAPTURE_MAX_WIDTH,
  CAPTURE_MIN_WIDTH,
  clipboardV1,
  clipboardActionsV1,
  commandsV1,
  computerControlV1,
  COMPUTER_CONTROL_ACTIONS,
  COMPUTER_CONTROL_ERROR_CODES,
  desktopCanvasV1,
  DESKTOP_CANVAS_MEDIA_MODES,
  dragV1,
  DRAG_MAX_PATHS,
  inputV1,
  intentsV1,
  INTENTS_MAX_INLINE_BYTES,
  INTENTS_MAX_PATHS,
  SEMANTIC_PAYLOAD_TYPES,
  islandSurfaceV1,
  ISLAND_SURFACE_ACTION_ICONS,
  ISLAND_SURFACE_ATTENTION_MAX,
  ISLAND_SURFACE_ATTENTION_WINDOW_MS,
  ISLAND_SURFACE_BANNER_ACTION_TONES,
  ISLAND_SURFACE_BANNER_GROWS,
  ISLAND_SURFACE_BUILTIN_HOVER_CATEGORIES,
  ISLAND_SURFACE_DEBOUNCE_MS,
  ISLAND_SURFACE_DEFAULT_BANNER_TTL_MS,
  ISLAND_SURFACE_DEFAULT_ELEVATED_LINE_TTL_MS,
  ISLAND_SURFACE_DEFAULT_GLOW_TTL_MS,
  ISLAND_SURFACE_DEFAULT_HOLD_TTL_MS,
  ISLAND_SURFACE_DEFAULT_LINE_TTL_MS,
  ISLAND_SURFACE_DEFAULT_PAGE_REQUEST_TTL_MS,
  ISLAND_SURFACE_DEFAULT_PROGRESS_TTL_MS,
  ISLAND_SURFACE_DEFAULT_STATUS_TTL_MS,
  ISLAND_SURFACE_DEFAULT_URGENT_HOVER_CARD_TTL_MS,
  ISLAND_SURFACE_DEFAULT_WINGS_TTL_MS,
  ISLAND_SURFACE_DISMISS_DEMOTE_THRESHOLD,
  ISLAND_SURFACE_FORBIDDEN_INTERRUPT_ICONS,
  ISLAND_SURFACE_GLOW_LANE_RANGE,
  ISLAND_SURFACE_GLOW_PRIORITY,
  ISLAND_SURFACE_GLOW_TONES,
  ISLAND_SURFACE_HOLD_COOLDOWN_MS,
  ISLAND_SURFACE_HOVER_CATEGORIES,
  ISLAND_SURFACE_KINDS,
  ISLAND_SURFACE_LANES,
  ISLAND_SURFACE_LANE_RANGE,
  ISLAND_SURFACE_LEVELS,
  ISLAND_SURFACE_LINE_PRIORITY,
  ISLAND_SURFACE_MAX_BADGE,
  ISLAND_SURFACE_MAX_BANNER_ACTIONS,
  ISLAND_SURFACE_MAX_BANNER_TTL_MS,
  ISLAND_SURFACE_MAX_HOLD_CONTINUOUS_MS,
  ISLAND_SURFACE_MAX_HOLD_MS,
  ISLAND_SURFACE_MAX_HOLD_TTL_MS,
  ISLAND_SURFACE_MAX_LABEL,
  ISLAND_SURFACE_MAX_PAGE_REQUEST_TTL_MS,
  ISLAND_SURFACE_MAX_SEGMENTS,
  ISLAND_SURFACE_MAX_STATUS_TTL_MS,
  ISLAND_SURFACE_MAX_SUBTITLE,
  ISLAND_SURFACE_MAX_TEXT,
  ISLAND_SURFACE_MAX_TITLE,
  ISLAND_SURFACE_MAX_WINGS_TTL_MS,
  ISLAND_SURFACE_REVEAL_COOLDOWN_MS,
  ISLAND_SURFACE_SEGMENT_KINDS,
  ISLAND_SURFACE_STATUS_CHANGE_COOLDOWN_MS,
  ISLAND_SURFACE_STATUS_STATES,
  ISLAND_SURFACE_WINGS_COOLDOWN_MS,
  mcpClientV1,
  MCP_CLIENT_ERROR_CODES,
  INPUT_KEYS,
  INPUT_MAX_TEXT,
  INPUT_MODIFIERS,
  fileShelfV1,
  fuyuCountdownV1,
  fuyuMobileV1,
  MOBILE_CARD_KINDS,
  fuyuPomodoroV1,
  fuyuStockV1,
  fuyuWeatherV1,
  fuyuWorldClockV1,
  lyricsV1,
  macosWidgetsV1,
  MACOS_WIDGET_DEFAULT_CARD_ID,
  marketV1,
  mediaV1,
  messagesV1,
  mobileGrantsV1,
  MOBILE_GATEWAY_PLUGIN,
  MOBILE_SURFACE_LEVELS,
  ocrV1,
  OCR_MAX_INPUT_BYTES,
  pluginConfigV1,
  pluginStorageV1,
  pluginWindowsV1,
  pointerMonitorV1,
  POINTER_MONITOR_SCOPES,
  remindersV1,
  screenshotActionsV1,
  searchV1,
  secretsV1,
  settingsKvV1,
  SETTINGS_KV_KEYS,
  soundV1,
  SOUND_EVENTS,
  SOUND_MIN_INTERVAL_MS,
  systemControlV1,
  SYSTEM_CONTROL_SCOPES,
  SYSTEM_CONTROL_WRITE_METHODS,
  SYSTEM_POWER_ACTIONS,
  systemContextV1,
  IDLE_AFTER_SECONDS,
  SYSTEM_CONTEXT_EVENTS,
  textActionsV1,
  timersV1,
  todosV1,
  translatorV1,
  notificationsV1,
  NOTIFICATION_MAX_ACTIONS,
  fuyuDesktopWidgetsV1,
  DESKTOP_WIDGETS_MAX_PER_PLUGIN,
  DESKTOP_WIDGET_SIZES,
  DESKTOP_WIDGET_CHROMES,
  DESKTOP_WIDGET_ANCHORS,
  DESKTOP_WIDGET_CHANGE_KINDS,
  selectionV1,
  SELECTION_MAX_LENGTH,
  SELECTION_SOURCES,
  windowsManageV1,
  SNAP_LAYOUTS,
  WINDOWS_MANAGE_SCOPES,
  WINDOWS_MANAGE_WRITE_METHODS,
};
export { RUST_METHODS } from "./generated/rust.mjs";
export { COMMAND_VIEW_ERRORS, COMMAND_VIEW_LIMITS, COMMAND_VIEW_TYPES, VIEW_FORM_FIELD_TYPES, VIEW_GRID_ASPECTS, VIEW_GRID_COLUMNS, VIEW_RESERVED_SHORTCUTS, VIEW_TONES } from "./services/commands.mjs";
export const SERVICES = Object.freeze([
  accountsV1.name,
  actionsV1.name,
  agentsV1.name,
  agentsControlV1.name,
  agentsTranscriptV1.name,
  aiV1.name,
  appearanceV1.name,
  approvalsV1.name,
  askV1.name,
  biometricsV1.name,
  calendarV1.name,
  captureV1.name,
  clipboardV1.name,
  clipboardActionsV1.name,
  commandsV1.name,
  computerControlV1.name,
  desktopCanvasV1.name,
  dragV1.name,
  fileShelfV1.name,
  fuyuCountdownV1.name,
  fuyuMobileV1.name,
  fuyuPomodoroV1.name,
  fuyuStockV1.name,
  fuyuWeatherV1.name,
  fuyuWorldClockV1.name,
  inputV1.name,
  intentsV1.name,
  islandSurfaceV1.name,
  lyricsV1.name,
  macosWidgetsV1.name,
  mcpClientV1.name,
  marketV1.name,
  mediaV1.name,
  messagesV1.name,
  mobileGrantsV1.name,
  ocrV1.name,
  pluginConfigV1.name,
  pluginStorageV1.name,
  pluginWindowsV1.name,
  pointerMonitorV1.name,
  remindersV1.name,
  screenshotActionsV1.name,
  searchV1.name,
  secretsV1.name,
  settingsKvV1.name,
  soundV1.name,
  systemControlV1.name,
  systemContextV1.name,
  textActionsV1.name,
  timersV1.name,
  todosV1.name,
  translatorV1.name,
]);
export const EXPERIMENTAL_SERVICES = hostValue("EXPERIMENTAL_SERVICES", Object.freeze([]));
