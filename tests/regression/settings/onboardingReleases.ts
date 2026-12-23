import { BUNDLED_RELEASES } from "../../../src/desktop/ui/features/updater/bundledReleases";
import whatsNewIndex from "../../../src/desktop/ui/windows/settings/whatsNewIndex.json";

export const FIRST_UPGRADE = { from: "9.0.0", to: "9.1.0-beta.1" };
export const SPAN_UPGRADE = { from: "9.1.0-beta.1", between: "9.1.0-beta.2", to: "9.1.0-beta.3" };

const note = (zh: string[], en: string[]) =>
  `## 更新内容\n\n${zh.map((line) => `- ${line}`).join("\n")}\n\n---\n\n## What's New\n\n${en.map((line) => `- ${line}`).join("\n")}\n`;

const NOTES: Record<string, string> = {
  [FIRST_UPGRADE.from]: note(["**旧版本**：不该出现在升级说明里。"], ["**Old release**: never part of the upgrade notes."]),
  [FIRST_UPGRADE.to]: note(
    ["**Agent 会话页焕新**：多了几套布局。", "**面板顶栏收纳**：放不下的页面收进菜单。", "**外观更细**：字体可以单独选。", "**修复**：额度过期后会自己补查。"],
    ["**New Agent sessions page**: more layouts to pick from.", "**Panel header overflow**: pages that do not fit move into a menu.", "**Finer appearance**: pick the font on its own.", "**Fixes**: expired quota is checked again."],
  ),
  [SPAN_UPGRADE.between]: note(
    ["**会话列表更全**：别的程序里开的会话也列出来。", "**计时器处处一致**：几个地方的倒计时一起变。"],
    ["**Fuller session list**: sessions opened elsewhere are listed too.", "**Timers agree everywhere**: every countdown changes together."],
  ),
  [SPAN_UPGRADE.to]: note(
    ["**侧边翼跟着计时走**：侧边翼里的倒计时马上更新。", "**指定的程序不算全屏**：名单里的程序铺满屏幕时岛留在原处。"],
    ["**Side docks follow the timer**: the countdown in a side dock updates at once.", "**Listed apps do not count as full screen**: the island stays put."],
  ),
};

const setting = (page: string, since: string, group: [string, string], title: [string, string]) => ({
  page, since, "zh-CN": { group: group[0], title: title[0] }, en: { group: group[1], title: title[1] },
});

const NEW_SETTINGS = [
  setting("themeStyle", FIRST_UPGRADE.from, ["外观", "Look"], ["旧版本加的设置", "Setting from an older release"]),
  setting("behaviorPower", SPAN_UPGRADE.to, ["不当全屏", "Not full screen"], ["示例程序名单", "Sample app list"]),
  setting("behaviorPower", SPAN_UPGRADE.to, ["不当全屏", "Not full screen"], ["示例进程名", "Sample process name"]),
  setting("agentSessions", SPAN_UPGRADE.between, ["会话列表", "Session list"], ["示例会话来源", "Sample session source"]),
  setting("agents", "9.1.0-beta.4", ["会话", "Sessions"], ["还没发布的设置", "Setting from a later release"]),
];

BUNDLED_RELEASES.splice(0, Infinity, ...Object.entries(NOTES).map(([version, text]) => ({ version, date: "2030-01-02", load: async () => text })));
(whatsNewIndex.entries as unknown[]).splice(0, Infinity, ...NEW_SETTINGS);
