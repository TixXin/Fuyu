import { checkTuckModes, tuckModeButton } from "./settings-tuck-mode";
import { act } from "react";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import type { SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { until } from "../shared/pollUntil";
import { commands, mailCalls, REPLY_MARKER, replyMarkerCalls, themeMarket } from "../shared/settingsMocks";
import { checkGlassLooks } from "./settings-glass-looks";
import { checkIdleDimSettings } from "./settings-idle-dim";
import { checkPanelFadeSettings } from "./settings-panel-fade";
import { checkNotchPreview } from "./settings-notch-preview";
import { checkCollapsedLanes } from "./settings-collapsed-lanes";
import { checkClipboardStorage } from "./settings-clipboard-storage";
import { checkCustomPanels, checkIslandLayout, checkIslandPages } from "./settings-island-layout";
import { checkAgentNoticeSettings } from "./settings-agent-notice";
import { checkAgentConfigDirs } from "./settings-agent-config-dirs";
import { checkClaudeGap } from "./settings-claude-gap";
import { checkUsageRingsRecovery } from "./settings-usage-rings";
import { checkWorkbuddyBalance } from "./settings-workbuddy-balance";
import { checkCostBreakdown } from "./settings-cost-breakdown";
import { checkMessageNotice, checkMessageSources } from "./settings-im-sources";
import { checkThemeMarket } from "./settings-theme-market";
import { checkTopBarPlacement } from "./settings-top-bar";
import { checkDockSettings } from "./settings-dock";
import { checkDesktopWidgetsSettings } from "./settings-desktop-widgets";

type Helpers = {
  check: (condition: unknown, message: string) => void;
  click: (selector: string) => Promise<void>;
  element: <T extends HTMLElement>(selector: string) => T;
  openPage: (category: SettingsCategory) => Promise<void>;
  settingRow: (title: string) => HTMLElement | undefined;
  texts: (selector: string) => string;
  type: (input: HTMLInputElement, value: string) => Promise<void>;
};

export async function checkPanelSettings({ check, click, element, openPage, settingRow, texts, type }: Helpers) {
  const storedSettings = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { opacity?: number; carryOverIncompleteTodos?: boolean; autoTuckHoldMusic?: boolean; autoTuckHoldMessages?: boolean; lyricsIslandCenter?: boolean; maximizedAutoTuck?: boolean };
  await openPage("appearance"); check(document.querySelector(".position-diagram__screen--active .position-diagram__island") && !document.querySelector(".preset-name-input"), "Appearance > Position and size draws the screens and sizes; the look and the saved themes are in their own tabs");
  await checkTopBarPlacement(check, openPage);
  await checkDockSettings(check, openPage);
  await checkDesktopWidgetsSettings(check, openPage);
  const layoutReset = () => [...document.querySelectorAll<HTMLButtonElement>(".appearance-reset")].find((button) => button.textContent === "恢复默认外观");
  const stored = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { opacity?: number; showTitle?: boolean };
  const before = stored(); await act(async () => { layoutReset()!.click(); }); await click(".appearance-reset--danger");
  check(stored().opacity === before.opacity && stored().showTitle === DEFAULT_SETTINGS.showTitle, "Appearance has its own reset, for sizes and display only");
  await openPage("theme"); await click(".appearance-reset");
  check(storedSettings().opacity === 60, "The first reset click only asks for confirmation");
  await click(".appearance-reset__confirm .appearance-reset:not(.appearance-reset--danger)");
  check(storedSettings().opacity === 60 && document.querySelector(".appearance-reset"), "Cancelling keeps the appearance");
  await click(".appearance-reset"); await click(".appearance-reset--danger");
  check(storedSettings().opacity === DEFAULT_SETTINGS.opacity && storedSettings().carryOverIncompleteTodos === false, "Confirming resets the appearance and keeps todo settings");
  await openPage("themeStyle"); await checkPanelFadeSettings(check); await checkIdleDimSettings(check); await checkGlassLooks(check); await checkNotchPreview(check);
  await openPage("agentRings"); await checkClaudeGap(check, openPage); await checkUsageRingsRecovery(check); await checkCostBreakdown(check); await checkWorkbuddyBalance(check, settingRow);
  await openPage("agentAlerts"); await checkAgentNoticeSettings(check);
  await openPage("islandLayout"); await checkIslandLayout(check); await checkIslandPages(check); await checkCustomPanels(check);
  await checkCollapsedLanes(check);
  await openPage("clipboardHistory"); await checkClipboardStorage(check);

  await openPage("theme");
  await checkThemeMarket(check, () => openPage("overview"), (offline, savedAt) => { Object.assign(themeMarket, { offline, savedAt: savedAt ?? null }); });

  await openPage("music");
  const waveLink = () => settingRow("在收起的岛上显示音乐波形")?.querySelector<HTMLButtonElement>(".settings-link-button");
  check(waveLink()?.textContent === "右侧第 5 个 · 调整 ›" && !settingRow("在收起的岛上显示音乐波形")?.querySelector("input"), "The music page only links to where the wave sits on the island");
  await act(async () => { waveLink()!.click(); await new Promise((resolve) => setTimeout(resolve, 50)); });
  check(document.querySelector(".settings-sidebar__item[data-category='islandLayout']")?.getAttribute("aria-current") === "page"
    && document.querySelector(".lane-chip[data-item='music']")?.classList.contains("lane-chip--found"), "Its link opens the island layout and points at the music chip");

  await openPage("behaviorTuck");
  const holdRow = (title: string) => settingRow(title)?.querySelector<HTMLInputElement>("input");
  const holdChip = (label: string) => [...(settingRow("这些时候不收起")?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((button) => button.textContent === label);
  check(texts(".settings-group__title") === "什么时候收起|指定的软件|隐藏后的样子|露出" && texts(".tuck-settings__strip-row .settings-thumbs__label") === "标准露边|极简细线|贴边隐身" && Boolean(document.querySelector(".tuck-preview .tuck-mock__island")),
    "Tuck starts with when to tuck and the apps, then a live preview and three thumbnails for the tucked edge");
  await checkTuckModes(check);
  check(!settingRow("这些时候不收起"), "Idle tuck holds are hidden while idle tuck is off");
  await act(async () => { tuckModeButton("闲着就收")!.click(); });
  check(["待办", "Agent", "消息"].every((label) => holdChip(label)?.getAttribute("aria-pressed") === "true") && holdChip("音乐")?.getAttribute("aria-pressed") === "false",
    "Idle tuck holds are one row of chips: todo, agent and unread messages on, music off by default");
  check(!settingRow("这些时候不收起")?.closest("details") && [...document.querySelectorAll<HTMLElement>(".settings-group")].find((group) => group.querySelector(".settings-group__title")?.textContent === "露出")?.querySelector(".settings-row:last-child .settings-row__title")?.textContent === "最小化按钮" && settingRow("鼠标移到隐藏的岛上")?.checkVisibility(),
    "The holds stay in view and the minimize button closes the Sliding out group");
  const tuckedHover = settingRow("鼠标移到隐藏的岛上");
  const tuckedHoverButton = (label: string) => [...(tuckedHover?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((button) => button.textContent === label);
  check(tuckedHoverButton("只露出岛")?.getAttribute("aria-pressed") === "true", "Hovering a tucked island only slides it out by default");
  await act(async () => { tuckedHoverButton("展开面板")?.click(); });
  check((JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { tuckedHoverAction?: string }).tuckedHoverAction === "expand"
    && tuckedHoverButton("展开面板")?.getAttribute("aria-pressed") === "true",
    "Choosing to open the panel from a tucked island is saved");
  check(tuckedHover && tuckedHover.scrollWidth <= tuckedHover.clientWidth, "The tucked-hover choice fits its row");
  const autoTuckTitles = ["全屏时贴边隐藏", "前台窗口最大化时自动贴边", "浏览器在前台时自动贴边"];
  check(holdRow("全屏时贴边隐藏")?.checked === true && holdRow("前台窗口最大化时自动贴边")?.checked === false && holdRow("浏览器在前台时自动贴边")?.checked === false && autoTuckTitles.every((title) => { const row = settingRow(title); return Boolean(row && row.closest(".settings-group")?.querySelector(".settings-group__title")?.textContent === "什么时候收起" && row.scrollWidth <= row.clientWidth); }), "When-to-tuck lists full-screen, maximized and browser auto-tuck switches without overflowing");
  await act(async () => { holdRow("前台窗口最大化时自动贴边")!.click(); }); await openPage("behaviorPower");
  check(holdRow("前台窗口最大化时自动贴边")?.checked === true && storedSettings().maximizedAutoTuck === true, "Tuck and Full-screen pages share the same maximizedAutoTuck switch");
  await act(async () => { holdRow("前台窗口最大化时自动贴边")!.click(); }); await openPage("behaviorTuck");
  await act(async () => { holdChip("消息")!.click(); }); await act(async () => { holdChip("音乐")!.click(); }); await openPage("music");
  check(holdRow("音乐播放中不收起")?.checked === true && storedSettings().autoTuckHoldMusic === true && storedSettings().autoTuckHoldMessages === false, "The music page shows the same stay-out-while-playing switch as Behavior");
  const prevLyricsOn = Boolean(holdRow("在收起的岛上显示当前歌词")?.checked), prevCenter = Boolean(storedSettings().lyricsIslandCenter);
  if (!prevLyricsOn) await act(async () => { holdRow("在收起的岛上显示当前歌词")!.click(); }); check(holdRow("音乐信息居中")?.checked === false, "Center music info starts off under the island lyrics switch"); await act(async () => { holdRow("音乐信息居中")!.click(); }); check(storedSettings().lyricsIslandCenter === true, "Toggling Center music info persists lyricsIslandCenter"); if (holdRow("音乐信息居中")?.checked !== prevCenter) await act(async () => { holdRow("音乐信息居中")!.click(); }); if (holdRow("在收起的岛上显示当前歌词")?.checked !== prevLyricsOn) await act(async () => { holdRow("在收起的岛上显示当前歌词")!.click(); });

  const agentPolls = () => commands.filter(command => command === "get_agent_status").length;
  const pollsAway = agentPolls();
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 1_200)); });
  check(agentPolls() === pollsAway, "Agent status is not polled while its page is closed");

  await act(async () => {
    localStorage.setItem("fuyu-settings-focus", JSON.stringify({ section: "savePath", requestedAt: Date.now() }));
    window.dispatchEvent(new StorageEvent("storage", { key: "fuyu-settings-focus", newValue: "x", storageArea: localStorage }));
  });
  check(element(".settings-sidebar__item[data-category='todos']").getAttribute("aria-current") === "page", "A save path request from the island opens the todos page");
  check(await until(() => document.querySelector(".editor-panel .save-path-panel--attention")), "A save path request from the island highlights the save path");
  await click(".save-path-panel .settings-link-button");
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 1_500)); });
  check(document.querySelector(".save-path-panel .save-path-saved"), "The saved confirmation stays long enough to notice");

  await checkMessageSources(check, openPage);
  const rows = () => [...document.querySelectorAll<HTMLElement>(".mail-settings__account")];
  check(rows().length === 2 && rows()[0].textContent?.includes("demo@qq.com"), "The mail page lists every mailbox");
  const rowButton = (row: number, text: string) => [...rows()[row].querySelectorAll<HTMLButtonElement>("button")].find((button) => button.textContent?.includes(text));
  await act(async () => { rowButton(1, "重新授权")!.click(); });
  const formEmail = () => element<HTMLInputElement>(".mail-settings__form input[type='email']");
  check(formEmail().value === "louis@163.com" && formEmail().disabled && !document.querySelector(".mail-settings__form input[type='text']"),
    "Re-authorizing fixes the address and hides the server field");
  await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".mail-settings__form button")].find((button) => button.textContent === "取消")!.click(); });
  await act(async () => { rowButton(0, "断开")!.click(); });
  check(!mailCalls.some((call) => call.command === "disconnect_qq_mail") && document.querySelector(".mail-settings__confirm"), "The first disconnect click only asks for confirmation");
  await act(async () => { rowButton(0, "确认断开")!.click(); });
  check(mailCalls.some((call) => call.command === "disconnect_qq_mail" && call.args.email === "demo@qq.com") && rows().length === 1,
    "Confirming disconnects and removes the mailbox");
  await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".settings-link-button")].find((link) => link.textContent === "添加邮箱")!.click(); }); await type(formEmail(), "new@example.edu.cn");
  await type(element<HTMLInputElement>(".mail-settings__form input[type='password']"), "code");
  check(!document.querySelector(".mail-settings__form input[type='text']"), "The server field stays out of the way until it is asked for");
  await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".mail-settings__form button")].find((button) => button.textContent === "自己填服务器")!.click(); });
  await type(element<HTMLInputElement>(".mail-settings__form input[type='text']"), "imap.example.edu.cn");
  await act(async () => { element<HTMLButtonElement>(".mail-settings__form button[type='submit']").click(); });
  check(mailCalls.some((call) => call.command === "connect_qq_mail" && call.args.host === "imap.example.edu.cn") && rows().length === 2,
    "Adding a mailbox sends the typed server and lists it");
  const saved = JSON.parse(localStorage.getItem("fuyu-qq-mail-settings") ?? "{}") as { accounts?: { email: string; host: string }[] };
  check(saved.accounts?.some((account) => account.email === "new@example.edu.cn" && account.host === "imap.example.edu.cn"),
    "The typed server is saved with the mailbox");
  await checkMessageNotice(check, openPage);

  await openPage("agentConnect");
  check(texts(".settings-subtabs__tab") === "连接状态|编辑器与标记|审批" && texts(".settings-page__title") === "AI Agent"
    && element(".settings-sidebar__item--active").dataset.category === "agents",
    "AI Agent's connection tab holds three pages: connection state, editors and marker, and approvals");
  await until(() => /回复状态标记/.test(element(".editor-panel").textContent ?? "") && document.querySelector(".editor-panel pre"));
  const connectGroups = [...document.querySelectorAll<HTMLElement>(".settings-group")];
  const markerGroup = connectGroups.find((group) => group.textContent?.includes("回复状态标记"));
  check(markerGroup && connectGroups.indexOf(markerGroup) === 0 && markerGroup.textContent!.includes("推荐打开") && !connectGroups.some((group) => group.textContent?.includes("安装/修复")), "The connection page opens with the reply status marker, marked as recommended, and no longer has the hooks card");
  const markerSwitch = markerGroup?.querySelector<HTMLInputElement>("[role='switch']");
  check(markerSwitch && !markerSwitch.checked && markerGroup!.textContent!.includes(REPLY_MARKER.path) && markerGroup!.querySelector("pre")?.textContent === REPLY_MARKER.content && markerGroup!.textContent!.includes(`实际写在 ${REPLY_MARKER.target}`) && markerGroup!.querySelector(".agent-reply-marker__file--error")?.textContent?.includes("这个文件指向的位置已经不在了"),
    "The reply status marker is off by default and shows each agent's prompt file (a link names its target, a dangling one says the place is gone) and the text it would write");
  await act(async () => { markerSwitch!.click(); });
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 20)); });
  check(replyMarkerCalls.join() === "true" && markerSwitch!.checked, "Switching the reply status marker on writes it");
  await checkAgentConfigDirs(check);

  await openPage("agentRemote"); await until(() => /devbox.*nas/s.test(element(".editor-panel").textContent ?? ""));
  check(/devbox.*nas/s.test(element(".editor-panel").textContent ?? "") && texts(".settings-group__title").includes("SSH 代理隧道"), "The SSH remote page lists both the remote hosts and the SSH proxy tunnel section");
  await openPage("agents"); await until(() => agentPolls() > pollsAway && document.querySelector(".agent-hooks-summary .agent-hook-action--fix"));
  check(agentPolls() > pollsAway, "The on-the-island page reads the agents' state");
  const summary = element(".agent-hooks-summary"), installAll = summary.querySelector<HTMLButtonElement>(".agent-hook-action--fix");
  check(summary.textContent?.includes("还没有连接任何 Agent") && installAll?.textContent === "全部连接", "With no hooks anywhere the agents page opens with a summary that offers Install all");
  await act(async () => { installAll!.click(); await new Promise(resolve => setTimeout(resolve, 20)); });
  check(commands.includes("install_agent_status_hooks") && element(".settings-tabs__tab--active").dataset.tab === "agents", "Install all on the agents page installs every hook, remote hosts included");
  const codexInstall = element('.agent-provider-card[data-provider="codex"]').querySelector<HTMLButtonElement>(".agent-hook-action--install");
  check(codexInstall?.textContent === "连接", "A card whose agent has no hooks yet offers its own Install");
  await act(async () => { codexInstall!.click(); await new Promise(resolve => setTimeout(resolve, 20)); });
  check(commands.includes("install_agent_hooks") && !commands.includes("uninstall_agent_status_hooks"), "Install on a card sets up that agent alone");
  check(texts(".settings-group__title").includes("连接设置") && document.body.textContent?.includes("自动连接新 Agent") && document.body.textContent?.includes("全部重新连接"), "The hook settings group has the auto setup switches and Reinstall all");
  const primaryCards = [...document.querySelectorAll<HTMLElement>(".agent-provider-grid:not(.agent-provider-grid--more) .agent-provider-card")], moreToggle = element<HTMLButtonElement>(".agent-providers__more-toggle");
  check(primaryCards.map((card) => card.dataset.provider).join("|") === "codex|claudeCode" && moreToggle.getAttribute("aria-expanded") === "false", "Detected agents are shown in the primary grid while undetected ones start folded");
  await act(async () => { moreToggle.click(); }); check(moreToggle.getAttribute("aria-expanded") === "true" && document.querySelectorAll(".agent-provider-grid--more .agent-provider-card").length > 0, "Expanding more agents reveals the rest of the supported agents");
  localStorage.removeItem("fuyu-agent-session-filters");
  await openPage("agentSessions");
  const filterGroup = () => [...document.querySelectorAll<HTMLElement>(".settings-group")].find((group) => group.textContent?.includes("隐藏会话"))!;
  const filterInput = filterGroup().querySelector<HTMLInputElement>(".session-filter__form input")!;
  await type(filterInput, "E:\\Projects\\scratch");
  await act(async () => { filterGroup().querySelector<HTMLFormElement>(".session-filter__form")!.requestSubmit(); });
  const savedFilters = JSON.parse(localStorage.getItem("fuyu-agent-session-filters") ?? "[]") as { kind: string; value: string }[];
  check(savedFilters.length === 1 && savedFilters[0].kind === "folder" && savedFilters[0].value === "E:\\Projects\\scratch" && filterInput.value === "" && filterGroup().querySelector(".session-filter__value")?.textContent === "E:\\Projects\\scratch", "Adding a hide-sessions rule saves and lists it");
  await act(async () => { filterGroup().querySelector<HTMLButtonElement>(".session-filter__remove")!.click(); });
  check(localStorage.getItem("fuyu-agent-session-filters") === "[]" && !filterGroup().querySelector(".session-filter__value"), "Removing the rule clears it");
}
