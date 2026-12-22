import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { Cpu, Flame, Sparkles } from "lucide-react";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { applyDocumentSkin } from "../../../src/desktop/ui/lib/theme/useWindowSkin";
import { WidgetFrame } from "../../../src/desktop/ui/components/island-widget/WidgetFrame";
import { CustomPanelPage } from "../../../src/desktop/ui/windows/island/custom-panels/CustomPanelPage";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import { CalendarPanel } from "../../../src/desktop/ui/features/calendar/CalendarPanel";
import { CALENDAR_PREFS_KEY } from "../../../src/desktop/ui/features/calendar/storage";
import { TimerPanel } from "../../../src/desktop/ui/features/timer/TimerPanel";
import { BREAK_REMINDERS_KEY, TIMER_RECENTS_KEY } from "../../../src/desktop/ui/features/timer/storage";
import { TIMERS_KEY, TIMERS_MIGRATED_KEY } from "../../../src/desktop/ui/features/timer/store";
import { MusicPlayerPanel } from "../../../src/desktop/ui/features/media/MusicPlayerPanel";
import { ClipboardHistoryPanel } from "../../../src/desktop/ui/features/clipboard/ClipboardHistoryPanel";
import { FileShelfPanel } from "../../../src/desktop/ui/features/file-shelf/FileShelfPanel";
import { ScreenshotHistoryPanel } from "../../../src/desktop/ui/features/screenshot/ScreenshotHistoryPanel";
import { MessagesPanel } from "../../../src/desktop/ui/features/messages/Messages";
import { useMail } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import { useQQNotifications } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import { useWeChatReminders } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import { useImSources } from "../../../src/desktop/ui/features/messages/im-sources/useImSources";
import { IM_SOURCE_IDS, type ImSourceId } from "../../../src/desktop/ui/features/messages/im-sources/imSourcesState";
import { until } from "../shared/pollUntil";
import { CALENDAR_SNAPSHOT, createBatch2Data, FIXED_NOW, MEDIA_STATE, noop, TODO_PROPS } from "./onyxPagesFixtures";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
applyDocumentSkin("onyx");
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.setItem("fuyu-file-shelf-layout", "list");
localStorage.removeItem(CALENDAR_PREFS_KEY);
localStorage.removeItem(BREAK_REMINDERS_KEY);
localStorage.removeItem(TIMERS_KEY);
localStorage.removeItem(TIMERS_MIGRATED_KEY);
localStorage.removeItem(TIMER_RECENTS_KEY);

const now = Math.floor(Date.now() / 60_000) * 60_000;
Date.now = () => now;
const data = createBatch2Data(now);
mockIPC((command, payload) => {
  const args = (payload ?? {}) as Record<string, unknown>;
  switch (command) {
    case "screenshot_history": return data.shots;
    case "get_qq_mail_state": return [data.mailbox];
    case "get_qq_notification_state": return data.qqSnapshot;
    case "get_wechat_reminder_state": return data.wechatSnapshot;
    case "get_im_sources_state":
      return (typeof args.source === "string" ? [args.source as ImSourceId] : IM_SOURCE_IDS).map(data.imSnapshot);
    case "get_builtin_plugins":
      return [{ id: "messages", kind: "builtin", enabled: true, background: [], config: { qq: true, wechat: true, mail: true, layout: "inbox" } }];
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows("main");

const MetricWidget = () => (
  <WidgetFrame icon={Cpu} title="系统状态" aside="42%">
    <span className="island-widget__big">100%</span>
    <span className="island-widget__sub">已充满</span>
  </WidgetFrame>
);
const StreakWidget = () => (
  <WidgetFrame icon={Flame} title="连续专注" aside="12 天">
    <span className="island-widget__big">48</span>
    <span className="island-widget__sub">距离里程碑</span>
  </WidgetFrame>
);
const NoteWidget = () => (
  <WidgetFrame icon={Sparkles} title="今日焦点">
    <span className="island-widget__headline">曜石主题换皮</span>
    <span className="island-widget__sub">深浅色与液态玻璃均清晰可读</span>
  </WidgetFrame>
);

const registry = windowSlots("island");
registry.add("island.widget/v1", { id: "onyx-metric", sizes: ["s"], label: "系统状态", component: MetricWidget }, "@test/onyx-metric", { external: true });
registry.add("island.widget/v1", { id: "onyx-streak", sizes: ["s"], label: "连续专注", component: StreakWidget }, "@test/onyx-streak", { external: true });
registry.add("island.widget/v1", { id: "onyx-note", sizes: ["m"], label: "今日焦点", component: NoteWidget }, "@test/onyx-note", { external: true });

localStorage.setItem("fuyu-custom-panels", JSON.stringify({
  version: 1,
  panels: [{
    id: "fuyu",
    name: "",
    icon: "star",
    mode: "grid",
    items: [
      { widget: "onyx-metric", size: "s", x: 0, y: 0, w: 15, h: 15 },
      { widget: "onyx-streak", size: "s", x: 16, y: 0, w: 15, h: 15 },
      { widget: "onyx-note", size: "m", x: 32, y: 0, w: 31, h: 15 },
    ],
  }],
}));

function MessagesFixture() {
  const qqMail = useMail(false);
  const qqNotifications = useQQNotifications(false);
  const wechatReminders = useWeChatReminders(false);
  const imSources = useImSources(false);
  return (
    <MessagesPanel
      qqMail={qqMail}
      qqNotifications={qqNotifications}
      wechatReminders={wechatReminders}
      imSources={imSources}
      source="qq"
      enabledSources={{ qq: true, wechat: true, qqMail: true }}
      onSourceChange={noop}
      layout="inbox"
    />
  );
}

function Fixture() {
  return (
    <>
      <div className="onyx-page-frame onyx-page-frame--home" data-page="home">
        <CustomPanelPage panelId="fuyu" motion={false} />
      </div>
      <div className="onyx-page-frame" data-page="todo">
        <TodoIslandPage {...TODO_PROPS} />
      </div>
      <div className="onyx-page-frame" data-page="calendar">
        <CalendarPanel snapshot={CALENDAR_SNAPSHOT} now={FIXED_NOW} onRefresh={noop} onOpenSettings={noop} />
      </div>
      <div className="onyx-page-frame" data-page="timer">
        <TimerPanel isOpen={false} />
      </div>
      <div className="onyx-page-frame" data-page="music">
        <MusicPlayerPanel
          mediaState={MEDIA_STATE}
          isTrackChanging={false}
          commandError={null}
          onOpenSettings={noop}
          onPlayPause={noop}
          onNext={noop}
          onPrevious={noop}
        />
      </div>
      <div className="onyx-page-frame" data-page="clipboard">
        <ClipboardHistoryPanel
          snapshot={data.clipboard}
          onCopyItem={() => true}
          onToggleFavorite={noop}
          onUpdateNote={() => true}
          onDeleteItem={noop}
          onClear={noop}
        />
      </div>
      <div className="onyx-page-frame" data-page="inbox">
        <FileShelfPanel shelf={data.shelf} isDropTarget={false} revealOnDoubleClick={false} supportsQuickLook={false} />
      </div>
      <div className="onyx-page-frame" data-page="history">
        <ScreenshotHistoryPanel />
      </div>
      <div className="onyx-page-frame" data-page="messages">
        <MessagesFixture />
      </div>
    </>
  );
}

const automated = new URLSearchParams(location.search).has("test");
await act(async () => {
  createRoot(document.getElementById("fixture")!).render(
    <StrictMode>
      <I18nProvider>
        <Fixture />
      </I18nProvider>
    </StrictMode>,
  );
});

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, label: string) => {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
};

async function runChecks() {
  try {
    await until(() =>
      document.querySelectorAll(".custom-panel__cell").length === 3
      && document.querySelectorAll('[data-page="history"] .screenshot-history__item').length === 2
      && document.querySelectorAll('[data-page="messages"] .inbox-row').length >= 1,
    5000);
    check(document.documentElement.dataset.skin === "onyx", "根元素挂上 data-skin=onyx");

    const homeCell = document.querySelector<HTMLElement>('[data-page="home"] .custom-panel__cell')!;
    const homeStyle = getComputedStyle(homeCell);
    check(
      homeStyle.borderRadius === "18px" && homeStyle.borderTopStyle === "solid" && homeStyle.boxShadow.includes("inset"),
      `首页组件卡套用曜石数据卡样式：radius=${homeStyle.borderRadius}`,
    );

    const todoComposer = document.querySelector<HTMLElement>('[data-page="todo"] .todo-island__composer')!;
    const todoRow = document.querySelector<HTMLElement>('[data-page="todo"] .todo-island-row')!;
    const todoDone = document.querySelector<HTMLElement>('[data-page="todo"] .todo-island-row--done')!;
    check(
      getComputedStyle(todoComposer).borderRadius === "10px"
      && getComputedStyle(todoRow).borderRadius === "10px"
      && getComputedStyle(todoRow).borderTopStyle === "solid"
      && getComputedStyle(todoDone).borderColor !== getComputedStyle(todoRow).borderColor,
      "待办输入框与行卡片套用曜石描边与完成态区分",
    );

    const calMonth = document.querySelector<HTMLElement>('[data-page="calendar"] .calendar-month')!;
    const calEventEl = document.querySelector<HTMLElement>('[data-page="calendar"] .calendar-event')!;
    const calToday = document.querySelector<HTMLElement>('[data-page="calendar"] .calendar-month__day--today')!;
    check(
      getComputedStyle(calMonth).borderRadius === "18px"
      && getComputedStyle(calMonth).boxShadow.includes("inset")
      && getComputedStyle(calEventEl).borderRadius === "10px"
      && getComputedStyle(calToday).backgroundColor !== "rgba(0, 0, 0, 0)",
      "日历月视图卡片、日程行与今日强调色符合曜石风格",
    );

    const timerStage = document.querySelector<HTMLElement>('[data-page="timer"] .timer-split__stage')!;
    const timerPreset = document.querySelector<HTMLElement>('[data-page="timer"] .timer-split__preset')!;
    const timerForm = document.querySelector<HTMLElement>('[data-page="timer"] .timer-panel__form')!;
    check(
      getComputedStyle(timerStage).borderRadius === "18px"
      && getComputedStyle(timerStage).boxShadow.includes("inset")
      && getComputedStyle(timerPreset).borderRadius === "16px"
      && getComputedStyle(timerForm).borderRadius === "10px",
      "计时器主舞台、预设卡与输入框符合曜石风格",
    );

    const musicHead = document.querySelector<HTMLElement>('[data-page="music"] .music-player__head')!;
    const musicPrimary = document.querySelector<HTMLElement>('[data-page="music"] .music-control-button--primary')!;
    check(
      getComputedStyle(musicHead).borderRadius === "18px"
      && getComputedStyle(musicHead).boxShadow.includes("inset")
      && getComputedStyle(musicPrimary).backgroundColor !== "rgba(0, 0, 0, 0)",
      "音乐头卡与强调色播放按钮符合曜石风格",
    );

    const clipRow = document.querySelector<HTMLElement>('[data-page="clipboard"] .island-list-row')!;
    const clipSearch = document.querySelector<HTMLElement>('[data-page="clipboard"] .island-list-search')!;
    const inboxRow = document.querySelector<HTMLElement>('[data-page="inbox"] .island-list-row')!;
    check(
      getComputedStyle(clipRow).borderRadius === "10px"
      && getComputedStyle(clipRow).borderTopStyle === "solid"
      && getComputedStyle(clipSearch).borderTopStyle === "solid"
      && getComputedStyle(inboxRow).borderTopStyle === "solid",
      "剪贴板与文件中转的搜索框与列表行套用曜石卡片样式",
    );

    const shotCard = document.querySelector<HTMLElement>('[data-page="history"] .screenshot-history__shot')!;
    const msgRow = document.querySelector<HTMLElement>('[data-page="messages"] .inbox-row')!;
    check(
      getComputedStyle(shotCard).borderRadius === "16px"
      && getComputedStyle(shotCard).borderTopStyle === "solid"
      && getComputedStyle(msgRow).borderRadius === "10px"
      && getComputedStyle(msgRow).borderTopStyle === "solid",
      "截图历史缩略卡与消息列表行套用曜石描边与圆角",
    );

    const frames = [...document.querySelectorAll<HTMLElement>(".onyx-page-frame")];
    check(frames.every((frame) => frame.scrollWidth <= frame.clientWidth + 1), "曜石全部 9 个功能页均无横向溢出");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
    console.error(error);
  }
}

if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  results.textContent = "演示：曜石皮肤下的 9 个岛内非会话功能页。加 ?test=1 运行检查。";
}
