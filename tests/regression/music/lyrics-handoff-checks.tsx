import { act, StrictMode, useState, type CSSProperties } from "react";
import type { Root } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { applyIslandNotch } from "../../../src/desktop/ui/windows/island/notch";
import type { CollapsedSlots } from "../../../src/desktop/ui/windows/island/types";
import { ensureIslandBuiltins } from "../../../src/desktop/ui/windows/island/slots/builtins";
import { karaokeWords } from "../../../src/desktop/ui/features/media/lyrics/lrc";
import type { MediaState } from "../../../src/desktop/ui/features/media/api";
import type { CurrentLyric } from "../../../src/desktop/ui/features/media/lyrics/useCurrentLyric";
import type { MessagePreview } from "../../../src/desktop/ui/features/messages/messagePreview";
import type { CollapsedMeeting } from "../../../src/desktop/ui/features/calendar/upcoming";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import { useAgentInterjection } from "../../../src/desktop/ui/features/agent-status/useAgentInterjection";
import type { QQNotificationsController } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import type { WeChatRemindersController } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import type { MailController } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import type { PluginNotificationsController } from "../../../src/desktop/ui/features/messages/island/usePluginNotifications";
import { useFixtureLines } from "../shared/islandLines";
import { animationsDone, until } from "../shared/pollUntil";

type Check = (condition: unknown, label: string) => void;

const QQ = { snapshot: { items: [] }, openQQ: async () => true } as unknown as QQNotificationsController;
const WECHAT = { snapshot: { pending: false }, openWeChat: async () => true } as unknown as WeChatRemindersController;
const MAIL = { preview: null, previewAccount: null } as unknown as MailController;
const PLUGINS: PluginNotificationsController = { notification: null, dismiss: () => {}, runAction: () => {}, post: () => {} };
const LOOK = { fill: "smooth", lit: "#ffffff", dim: "#777777", glow: false, follow: false } as const;
const REMIND_MS = 6000;

type LayoutOptions = {
  width: string;
  showTitle: boolean;
  centerLyric: boolean;
  slots?: CollapsedSlots;
};

const DEFAULT_LAYOUT: LayoutOptions = { width: "320px", showTitle: false, centerLyric: false };

let setPreview: (preview: MessagePreview | null) => void = () => {};
let setLyric: (lyric: CurrentLyric | null) => void = () => {};
let setMeeting: (meeting: CollapsedMeeting | null) => void = () => {};
let setSessions: (sessions: AgentSessionSummary[]) => void = () => {};
let setLayout: (layout: LayoutOptions) => void = () => {};

function Stage({ media }: { media: MediaState }) {
  const [preview, changePreview] = useState<MessagePreview | null>(null);
  const [lyric, changeLyric] = useState<CurrentLyric | null>(null);
  const [meeting, changeMeeting] = useState<CollapsedMeeting | null>(null);
  const [layout, changeLayout] = useState<LayoutOptions>(DEFAULT_LAYOUT);
  setPreview = changePreview; setLyric = changeLyric; setMeeting = changeMeeting; setLayout = changeLayout;
  useFixtureLines({ messages: { qq: QQ, wechat: WECHAT, mail: MAIL, plugin: PLUGINS, preview: preview }, agents: 0, status: { state: "idle", label: "" }, todoTitle: "剩余3个待办", lyricLine: lyric, centerLyric: layout.centerLyric, meeting: meeting, media });
  return <div className="stage" style={{ "--collapsed-island-width": layout.width } as CSSProperties}>
    <IslandShell
      mode="collapsed" page="todo" isTucked={false} isDetached showTitle={layout.showTitle} showCollapsedText
      collapsedSlots={layout.slots}
      appearanceMode="classic" nativeGlassState="disabled"
      features={{ todo: true, music: true, clipboard: false, shelf: false, qq: true, wechat: true, qqMail: true, agents: true, translation: false, calendar: false, screenshots: false, timer: false }}
      onOpenPage={() => {}} onPageChange={() => {}} onWindowDragStart={() => {}} onCollapse={() => {}}
      onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => {}} onOpenTranslator={() => {}}
      onTuck={() => {}} onReveal={() => {}} pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
      <span>待办清单</span>
    </IslandShell>
  </div>;
}

function AgentProbe() {
  const [sessions, changeSessions] = useState<AgentSessionSummary[]>([]);
  setSessions = changeSessions;
  const shown = useAgentInterjection(sessions, true, REMIND_MS);
  return <span className="agent-probe">{shown?.title ?? ""}</span>;
}

const agent = (phase: AgentSessionSummary["phase"]) => ({
  provider: "claudeCode", sessionId: "a", cwd: null, title: "重构歌词", model: null, effort: null,
  phase, lastMessage: null, updatedAt: phase === "waiting" ? 2 : 1, host: null, turnStartedAt: null,
}) as unknown as AgentSessionSummary;

const pause = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const summary = () => document.querySelector<HTMLElement>(".island__summary")!;
const lyricRow = () => document.querySelector<HTMLElement>(".island__summary-layer:last-child .island__lyric");
const settled = () => summary().children.length === 1 && !summary().querySelector(".island__summary-layer--incoming");
const probe = () => document.querySelector<HTMLElement>(".agent-probe")!.textContent;

async function waitFor(condition: () => boolean, label: string, timeout = 2000) {
  if (!(await until(condition, timeout))) throw new Error(`等待超时：${label}`);
}

export async function runLyricsHandoffChecks(root: Root, media: MediaState, check: Check) {
  await ensureIslandBuiltins();
  await act(async () => {
    root.render(<StrictMode><I18nProvider><Stage media={media} /><AgentProbe /></I18nProvider></StrictMode>);
  });

  const wideSlots: CollapsedSlots = {
    statusLight: <span className="test-wide-left" style={{ display: "block", width: 130, height: 18 }} />,
    agentCount: <span className="test-narrow-right" style={{ display: "block", width: 50, height: 18 }} />,
  };
  const bar = () => document.querySelector<HTMLElement>(".island__collapsed")!;
  const openBtn = () => bar().querySelector<HTMLElement>(".island__open-button")!;
  const leftEdge = () => bar().querySelector<HTMLElement>(".test-wide-left")!.getBoundingClientRect().right;
  const rightEdge = () => bar().querySelector<HTMLElement>(".test-narrow-right")!.getBoundingClientRect().left;
  const lyricBounds = () => {
    const row = lyricRow()!;
    const bot = row.querySelector<HTMLElement>(".island__agent-session-bot")!.getBoundingClientRect();
    const title = row.querySelector<HTMLElement>(".island__agent-session-title")!.getBoundingClientRect();
    return { bot, title, mid: (bot.left + title.right) / 2 };
  };

  const stageEl = () => document.querySelector<HTMLElement>(".stage")!;
  const layoutSettled = () => settled() && animationsDone(stageEl());
  const spaceCenter = () => (leftEdge() + rightEdge()) / 2;
  const barCenter = () => {
    const box = bar().getBoundingClientRect();
    return (box.left + box.right) / 2;
  };

  await act(async () => {
    setLayout({ width: "520px", showTitle: false, centerLyric: false, slots: wideSlots });
    setLyric({ text: "时光止步岁月停留", index: 2, longest: "时光止步岁月停留", song: true });
  });
  await waitFor(settled, "宽岛默认左对齐歌词稳定");
  await waitFor(layoutSettled, "宽岛默认左对齐布局动画稳定");
  check(lyricBounds().bot.left - leftEdge() < 28 && Math.abs(lyricBounds().mid - spaceCenter()) > 30, "默认关闭音乐信息居中时，宽岛下音乐信息保持左对齐");

  await act(async () => setLayout({ width: "520px", showTitle: false, centerLyric: true, slots: wideSlots }));
  await waitFor(settled, "宽岛居中歌词稳定");
  await waitFor(layoutSettled, "宽岛居中布局动画稳定");
  check(
    Math.abs(lyricBounds().mid - spaceCenter()) <= 2 && Math.abs(lyricBounds().mid - barCenter()) > 25,
    "开启音乐信息居中后，宽岛下短歌名/短歌词在左右组件之间的剩余空间水平居中（非整岛几何中心）",
  );

  await act(async () => setLyric(null));
  await waitFor(settled, "切回待办摘要");
  await waitFor(layoutSettled, "切回待办布局动画稳定");
  const todoBox = bar().querySelector<HTMLElement>(".island__active-task")!.getBoundingClientRect();
  check(todoBox.left - leftEdge() < 24, "开启音乐信息居中后，待办等其他摘要文字仍保持左对齐");

  await act(async () => {
    setLayout({ width: "520px", showTitle: true, centerLyric: true, slots: wideSlots });
    setLyric({ text: "时光止步岁月停留", index: 3, longest: "时光止步岁月停留" });
  });
  await waitFor(settled, "显示标题下歌词稳定");
  await waitFor(layoutSettled, "显示标题下布局动画稳定");
  const brandBox = bar().querySelector<HTMLElement>(".island__brand")!.getBoundingClientRect();
  const sepBox = lyricRow()!.querySelector<HTMLElement>(".island__agent-session-separator")!.getBoundingClientRect();
  check(sepBox.left - brandBox.right <= 10 && lyricBounds().bot.left - sepBox.right <= 8, "显示标题开启时，歌词仍紧挨标题排布不分离");

  const longLyric = "童年的荡秋千 随记忆一直晃到现在 这一句特别特别长长到一行放不下需要省略号来收尾才行";
  await act(async () => {
    setLayout({ width: "520px", showTitle: false, centerLyric: true, slots: wideSlots });
    setLyric({ text: longLyric, index: 4, longest: longLyric });
  });
  await waitFor(settled, "超长歌词稳定");
  await waitFor(layoutSettled, "超长歌词布局动画稳定");
  const titleEl = lyricRow()!.querySelector<HTMLElement>(".island__agent-session-title")!;
  const firstCharRange = document.createRange();
  firstCharRange.setStart(titleEl.firstChild!, 0);
  firstCharRange.setEnd(titleEl.firstChild!, 1);
  const firstCharBox = firstCharRange.getBoundingClientRect();
  const titleBox = titleEl.getBoundingClientRect();
  check(
    titleEl.scrollWidth > titleEl.clientWidth
      && lyricBounds().bot.left >= openBtn().getBoundingClientRect().left
      && Math.abs(firstCharBox.left - titleBox.left) <= 1.5
      && firstCharBox.right <= titleBox.right,
    "超长歌词在开启居中时回退至从句首开始显示，不截掉开头文字",
  );

  const longWords = karaokeWords({ timeMs: 0, text: longLyric }, 18000, true)!;
  await act(async () => {
    setLyric({ text: longLyric, index: 5, longest: longLyric, karaoke: { words: longWords, positionMs: 0, sampledAt: Date.now(), clock: "c-long", look: { ...LOOK, follow: true } } });
  });
  await waitFor(settled, "超长逐字歌词稳定");
  await waitFor(() => Boolean(lyricRow()?.querySelector(".karaoke--follow .karaoke__track--moving")), "超长逐字歌词跟随滚动就绪");
  const karaokeEl = lyricRow()!.querySelector<HTMLElement>(".karaoke--follow")!;
  const firstWordEl = karaokeEl.querySelector<HTMLElement>(".karaoke__word")!;
  check(
    Boolean(karaokeEl.querySelector(".karaoke__track--moving"))
      && Math.abs(firstWordEl.getBoundingClientRect().left - karaokeEl.getBoundingClientRect().left) <= 1.5,
    "超长逐字歌词在开启居中时从句首显示且 KaraokeText 跟随滚动照常工作",
  );

  await act(async () => {
    setLayout({ width: "320px", showTitle: false, centerLyric: true });
    applyIslandNotch({ width: 200, height: 32 });
    setLyric({ text: "刮风这天", index: 6, longest: "刮风这天" });
  });
  await waitFor(settled, "刘海窄翼歌词稳定");
  await waitFor(() => layoutSettled() && Boolean(document.querySelector(".island__notch-wing .island__lyric")), "刘海窄翼布局动画稳定");
  const notchWing = document.querySelector<HTMLElement>(".island__notch-wing--right")!;
  const notchLyric = notchWing.querySelector<HTMLElement>(".island__lyric");
  check(
    Boolean(notchLyric)
      && !getComputedStyle(notchLyric!).justifyContent.includes("center")
      && notchLyric!.querySelector<HTMLElement>(".island__agent-session-bot")!.getBoundingClientRect().left - notchWing.querySelector<HTMLElement>(".island__open-button")!.getBoundingClientRect().left <= 10,
    "刘海窄翼模式下歌词不受居中设置影响",
  );

  await act(async () => {
    applyIslandNotch(null);
    root.render(<StrictMode><I18nProvider><Stage key="handoff" media={media} /><AgentProbe /></I18nProvider></StrictMode>);
  });
  await waitFor(settled, "恢复初始待办状态");
  await waitFor(layoutSettled, "恢复初始待办布局动画稳定");

  const sampledAt = Date.now();
  const words = [{ text: "Oh ", startMs: 1000, endMs: 1300 }, { text: "I ", startMs: 1300, endMs: 1700 }, { text: "believe", startMs: 1700, endMs: 6000 }];
  await act(async () => setLyric({ text: "Oh I believe", index: 0, longest: "Oh I believe", karaoke: { words, positionMs: 1000, sampledAt, clock: "c1", look: LOOK } }));
  check(lyricRow()?.textContent === "Oh I believe", "收起的岛显示逐字歌词");

  await act(async () => setPreview({ source: "qq", title: "小林", body: "下午一起开会吗？", receivedAt: Date.now() }));
  await waitFor(settled, "消息进入");
  check(!lyricRow() && summary().textContent?.includes("下午一起开会吗"), "消息打断歌词");
  await pause(1200);
  const restoredFrom = Date.now();
  await act(async () => setPreview(null));
  const restoredBy = Date.now();
  check(getComputedStyle(lyricRow()!).animationDuration === "0s", "消息结束、歌词恢复时只走一次整体弹簧，不叠加换句动画");
  const believe = [...lyricRow()!.querySelectorAll<HTMLElement>(".karaoke__word")][2];
  const latest = 1700 - (1000 + (restoredFrom - sampledAt));
  const earliest = 1700 - (1000 + (restoredBy - sampledAt));
  const delay = Number.parseFloat(believe.style.animationDelay);
  check(delay < 0 && delay >= earliest - 50 && delay <= latest + 50, `恢复后逐字高亮按真实时间接上（延迟 ${Math.round(delay)}ms，应在 ${Math.round(earliest)}–${Math.round(latest)}ms 之间），不从句首重跑`);
  await waitFor(settled, "恢复完成");

  await act(async () => setLyric({ text: "in yesterday", index: 1, longest: "Oh I believe" }));
  const enter = getComputedStyle(lyricRow()!);
  check(enter.animationName === "taskFlowIn" && enter.animationDuration === "0.42s", "换句时新的一句轻量上移淡入");

  const startMs = Date.now() + 10 * 60_000;
  const event = { uid: "m1", title: "周会", startMs, endMs: startMs + 30 * 60_000, allDay: false, location: null, meetingLink: "https://meet.example.com/abc", calendar: "工作" };
  await act(async () => setMeeting({ upcoming: { event, minutes: 10 }, showTitle: true }));
  check(document.querySelector(".island-meeting")?.textContent?.includes("周会") && !lyricRow(), "会议提醒到点时先显示几秒会议");
  await act(async () => setSessions([agent("running")]));
  await act(async () => setSessions([agent("waiting")]));
  check(probe() === "重构歌词", "Agent 开始等你时插话");
  check(await until(() => probe() === "", 4300), "Agent 等你插话 4 秒后让回歌词，不再一直占住");
  check(await until(() => !document.querySelector(".island-meeting") && lyricRow()?.textContent === "in yesterday" && probe() === "重构歌词", 4000), "会议提醒几秒后回到歌词");
  check(document.querySelector(".island-meeting-join"), "回到歌词时加入会议按钮仍可点");
  check(probe() === "重构歌词", "到提醒时间还在等你，再插话一次");
  await waitFor(() => probe() === "", "再插话后让回", 6000);
  check(probe() === "", "再插话也是几秒后让回");
  await act(async () => setLyric(null));
  check(document.querySelector(".island-meeting"), "没在放歌词时会议提醒照常一直显示");
  await act(async () => setMeeting(null));
}
