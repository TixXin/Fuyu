import type { SettingsText } from "../../i18n/sections/settings/index.ts";
import { tuckModeOf } from "../../lib/settings/tuckMode.ts";
import type { IslandSettings } from "../../lib/settings/types.ts";
import { loadAgentApprovalSettings } from "../../features/agent-status/approvals/storage.ts";
import { loadAgentPushSettings } from "../../features/agent-status/push/storage.ts";
import { loadAgentSoundSettings } from "../../features/agent-status/sounds/storage.ts";
import type { SettingsCategory } from "../../features/plugin-kernel/settingsCategories.ts";

type Text = (s: SettingsText) => string;

export interface RowNeed {
  readonly page: SettingsCategory;
  readonly rows: (s: SettingsText) => readonly string[];
  readonly parent: Text;
  readonly choice?: Text;
  readonly met: (settings: IslandSettings) => boolean;
}

const glass = (s: SettingsText) => s.appearance.glass;
const tuck = (s: SettingsText) => s.expand;

export const ROW_NEEDS: readonly RowNeed[] = [
  {
    page: "messages",
    rows: (s) => [s.messageSources.barContent],
    parent: (s) => s.messageSources.noticeLabel,
    choice: (s) => s.messageSources.noticeLine,
    met: (settings) => settings.messageNotice === "line",
  },
  {
    page: "themeStyle",
    rows: (s) => [s.appearance.idleDim.seconds, s.appearance.idleDim.opacity],
    parent: (s) => s.appearance.idleDim.enable,
    met: (settings) => settings.idleDim,
  },
  {
    page: "themeStyle",
    rows: (s) => {
      const text = glass(s);
      return [
        text.look, text.style, s.appearance.glassStrength, text.backdrop, text.colorSource, text.colorStrength, text.blur, text.saturation, text.noise,
        text.flowSpeed, text.morph, text.blobScale, text.flowWhen, text.rim, text.rimWidth, text.sheen, text.specular, text.contrastGuard,
      ];
    },
    parent: (s) => s.appearance.title,
    choice: (s) => s.appearance.liquidGlass,
    met: (settings) => settings.appearanceMode === "liquidGlass",
  },
  {
    page: "themeStyle",
    rows: (s) => [glass(s).blur, glass(s).saturation, glass(s).noise],
    parent: (s) => glass(s).backdrop,
    choice: (s) => glass(s).backdrops.wallpaper,
    met: (settings) => settings.glassBackdrop !== "none",
  },
  {
    page: "themeStyle",
    rows: (s) => [glass(s).rimWidth],
    parent: (s) => glass(s).rim,
    met: (settings) => settings.glassRim,
  },
  {
    page: "islandLayout",
    rows: (s) => [s.collapsedItems.arrange.wingAlign, s.collapsedItems.arrange.toCenter],
    parent: (s) => s.layout.form,
    choice: (s) => s.layout.formOptions.notch,
    met: (settings) => settings.islandForm === "notch" || settings.islandForm === "auto",
  },
  {
    page: "islandLayout",
    rows: (s) => [s.collapsedItems.rules.centerConflict, s.collapsedItems.rules.textAlign],
    parent: (s) => s.layout.form,
    choice: (s) => s.layout.formOptions.top,
    met: (settings) => settings.islandForm !== "notch",
  },
  {
    page: "behavior",
    rows: (s) => [s.expand.hoverDelay],
    parent: (s) => s.expand.trigger,
    choice: (s) => s.expand.hover,
    met: (settings) => settings.expandTrigger === "hover" || settings.expandTrigger === "preview",
  },
  {
    page: "behavior",
    rows: (s) => [s.expand.hoverCollapseDelay],
    parent: (s) => s.expand.collapseMode,
    choice: (s) => s.expand.collapseModeOptions.leave,
    met: (settings) => settings.collapseMode === "leave" || Object.values(settings.pageCollapseModes).includes("leave"),
  },
  {
    page: "behavior",
    rows: (s) => [s.expand.hoverSwitchDelay],
    parent: (s) => s.expand.hoverSwitchPage,
    met: (settings) => settings.hoverSwitchPage,
  },
  {
    page: "behaviorMotion",
    rows: (s) => [s.expand.hoverHapticStrength],
    parent: (s) => s.expand.hoverHaptic,
    met: (settings) => settings.hoverHaptic,
  },
  {
    page: "behaviorTuck",
    rows: (s) => [tuck(s).tuckLipHeight],
    parent: (s) => tuck(s).tuckStyle,
    choice: (s) => tuck(s).tuckStyleEdge,
    met: (settings) => settings.tuckStyle !== "hidden",
  },
  {
    page: "behaviorTuck",
    rows: (s) => [tuck(s).tuckHint, tuck(s).tuckHintColor, tuck(s).tuckHintBreathe],
    parent: (s) => tuck(s).tuckStyle,
    choice: (s) => tuck(s).tuckStyleHidden,
    met: (settings) => settings.tuckStyle === "hidden",
  },
  {
    page: "behaviorTuck",
    rows: (s) => [tuck(s).tuckHintColor, tuck(s).tuckHintBreathe],
    parent: (s) => tuck(s).tuckHint,
    choice: (s) => tuck(s).tuckHintDot,
    met: (settings) => settings.tuckHintStyle !== "none",
  },
  {
    page: "behaviorTuck",
    rows: (s) => [s.layout.autoTuckSeconds, s.expand.holds, s.layout.autoTuckRetract, s.layout.autoTuckRetractDelay],
    parent: (s) => tuck(s).tuckMode,
    choice: (s) => tuck(s).tuckModes.idle,
    met: (settings) => settings.autoTuck,
  },
  {
    page: "behaviorTuck",
    rows: (s) => [s.gameMode.autoTuck, s.gameMode.windowTuck.maximized, s.gameMode.windowTuck.browser, s.gameMode.windowTuck.apps],
    parent: (s) => tuck(s).tuckMode,
    choice: (s) => tuck(s).tuckModes.scenes,
    met: (settings) => tuckModeOf(settings) !== "never",
  },
  {
    page: "behaviorTuck",
    rows: (s) => [s.layout.autoTuckRetractDelay],
    parent: (s) => s.layout.autoTuckRetract,
    met: (settings) => settings.autoTuckRetract,
  },
  {
    page: "sounds",
    rows: (s) => [s.sounds.quietRange],
    parent: (s) => s.sounds.quietHours,
    met: () => loadAgentSoundSettings().quietHours.enabled,
  },
  {
    page: "agentPush",
    rows: (s) => [s.agent.push.channel, s.agent.push.server, s.agent.push.key, s.agentNotice.table.pushMoved, s.agent.push.away, s.agent.push.test, s.agent.push.titleOnly],
    parent: (s) => s.agent.push.enabled,
    met: () => loadAgentPushSettings().enabled,
  },
  {
    page: "agentPush",
    rows: (s) => [s.agent.push.server, s.agent.push.key],
    parent: (s) => s.agent.push.channel,
    choice: (s) => s.agent.push.channels.bark,
    met: () => loadAgentPushSettings().channel === "bark",
  },
  {
    page: "agentPush",
    rows: (s) => [s.agent.push.titleOnly],
    parent: (s) => s.agent.push.channel,
    choice: (s) => s.agent.push.channels.ccConnect,
    met: () => loadAgentPushSettings().channel === "ccConnect",
  },
  {
    page: "agentApprovals",
    rows: (s) => [s.agent.approval.whenInFront, s.agentNotice.autoExpand.approval, s.agentNotice.autoExpand.question],
    parent: (s) => s.agent.approval.onIsland,
    met: () => loadAgentApprovalSettings().onIsland,
  },
  {
    page: "todos",
    rows: (s) => [s.todo.rotationSeconds],
    parent: (s) => s.todo.rotateTodos,
    met: (settings) => settings.rotateTodos,
  },
  {
    page: "musicLyrics",
    rows: (s) => [s.lyrics.appleMusic.token],
    parent: (s) => s.lyrics.appleMusic.title,
    met: (settings) => settings.lyricsAppleMusic,
  },
  {
    page: "music",
    rows: (s) => [s.musicBar.taskbar.content, s.musicBar.taskbar.idle],
    parent: (s) => s.musicBar.taskbar.show,
    met: (settings) => settings.lyricsTaskbar,
  },
];

export function rowNeeds(s: SettingsText, page: SettingsCategory, title: string): RowNeed[] {
  return ROW_NEEDS.filter((need) => need.page === page && need.rows(s).includes(title));
}

export function unmetNeed(s: SettingsText, page: SettingsCategory, title: string, settings: IslandSettings): RowNeed | undefined {
  return rowNeeds(s, page, title).find((need) => !need.met(settings));
}

export function parentTitles(s: SettingsText, page: SettingsCategory, title: string): string[] {
  return rowNeeds(s, page, title).map((need) => need.parent(s)).reverse();
}
