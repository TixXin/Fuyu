import { AGENT_APPROVAL_STORAGE_KEY, DEFAULT_AGENT_APPROVAL_SETTINGS } from "../../../src/desktop/ui/features/agent-status/approvals/storage";
import { FIRST_HINTS_STORAGE_KEY } from "../../../src/desktop/ui/windows/island/first-hints/storage";
import { ISLAND_LAST_PAGE_STORAGE_KEY } from "../../../src/desktop/ui/windows/island/storage";
import { ISLAND_SETTINGS_KEY } from "../../../src/desktop/ui/lib/settings/installState";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import { LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { deliverNotice } from "../../../src/desktop/ui/features/messages/plugin/notices";
import type { IslandNotice } from "../../../src/desktop/ui/lib/island-notices/service";
import { installBackend } from "./backend";
import { createWorld, type World } from "./world";

export type IslandFrame = Window & {
  __world: World;
  __emit: (event: string, payload: unknown) => Promise<void>;
  __seed?: (world: World) => void;
  __notice: (notice: IslandNotice) => boolean;
};

const params = new URLSearchParams(location.search);
const world = createWorld();
const host = window as unknown as IslandFrame;
(window.parent as unknown as IslandFrame).__seed?.(world);

const changed = {
  ...(params.get("format") === "vertical" ? { panelWidth: 560 } : {}),
  ...(world.initialPage ? { rememberLastPage: true } : {}),
  ...world.settings,
};
if (params.get("window") !== "settings") {
  localStorage.clear();
  localStorage.setItem(FIRST_HINTS_STORAGE_KEY, JSON.stringify({ dismissed: [], shown: {}, lastShownAt: 0, opens: 0, off: true }));
  localStorage.setItem(LOCALE_STORAGE_KEY, params.get("lang") === "en" ? "en" : "zh-CN");
  if (world.initialPage) localStorage.setItem(ISLAND_LAST_PAGE_STORAGE_KEY, world.initialPage);
  if (Object.keys(changed).length > 0) {
    localStorage.setItem(ISLAND_SETTINGS_KEY, JSON.stringify({ ...DEFAULT_SETTINGS, ...changed }));
    localStorage.setItem(AGENT_APPROVAL_STORAGE_KEY, JSON.stringify(DEFAULT_AGENT_APPROVAL_SETTINGS));
  }
}

const silentAudio = class {
  volume = 1;
  play() { return Promise.resolve(); }
  pause() {}
};
Object.assign(window, { Audio: silentAudio, AudioContext: undefined, webkitAudioContext: undefined });

const backend = installBackend(world);
host.__world = world;
host.__emit = backend.emit;
host.__notice = deliverNotice;

await Promise.all([
  import("../../../src/desktop/ui/features/agent-status/AgentSessionsPanel"),
  import("../../../src/desktop/ui/features/agent-status/AgentEmptyState"),
  import("../../../src/desktop/ui/features/todos/island/TodoIslandPage"),
  import("../../../src/desktop/ui/features/media/MusicPlayerPanel"),
  import("../../../src/desktop/ui/features/calendar/CalendarPanel"),
  import("../../../src/desktop/ui/features/clipboard/ClipboardHistoryPanel"),
  import("../../../src/desktop/ui/features/messages/Messages"),
  import("../../../src/desktop/ui/features/messages/arrivals/MessageArrivalsPanel"),
  import("../../../src/desktop/ui/features/translation/TranslationPanel"),
  import("../../../src/desktop/ui/features/timer/TimerPanel"),
  import("../../../src/desktop/ui/features/file-shelf/FileShelfPanel"),
  import("../../../src/desktop/ui/features/screenshot/ScreenshotHistoryPanel"),
  import("../../../src/desktop/ui/features/search/SearchPanel"),
  import("../../../src/desktop/ui/features/ask/AskPanel"),
  import("../../../src/desktop/ui/features/text-actions/TextActionsPanel"),
  import("../../../src/desktop/ui/features/actions/plugin/ActionsPage"),
]);

await import("../../../src/desktop/ui/main.tsx");
