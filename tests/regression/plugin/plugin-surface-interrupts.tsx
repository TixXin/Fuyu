import { act, StrictMode, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { IslandSurfaceSnapshot } from "@fuyu/plugin-services";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/island/IslandApp.css";
import { I18nProvider, preloadI18n, useLocale, type LocaleCode } from "../../../src/desktop/ui/i18n";
import { savePluginSurfacePref } from "../../../src/desktop/ui/lib/plugin-surface-prefs/storage";
import { notifyPluginSurfacePrefsChanged } from "../../../src/desktop/ui/lib/plugin-surface-prefs/usePluginSurfacePrefs";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings";
import { defineSlot, windowSlots, type IslandNoticeMeta } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { IslandSurfaceRunner } from "../../../src/desktop/ui/features/plugin-kernel/plugin/surfaceRunner";
import { useIslandContributed, useIslandContributions } from "../../../src/desktop/ui/features/plugin-kernel/useIslandContributions";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { IslandPages } from "../../../src/desktop/ui/windows/island/IslandPages";
import { useIslandNotice } from "../../../src/desktop/ui/windows/island/islandNotice";
import { NotchAlertLeading, NotchAlertTrailing, useActiveAlert } from "../../../src/desktop/ui/windows/island/NotchAlert";
import type { FirstHintsController } from "../../../src/desktop/ui/windows/island/first-hints/useFirstHints";
import type { IslandFeatures } from "../../../src/desktop/ui/windows/island/features";
import type { IslandMode, IslandPage } from "../../../src/desktop/ui/windows/island/types";
import { basePluginEntry, createInterruptMockHost } from "./pluginSurfaceInterruptFixtures";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
mockIPC(() => undefined, { shouldMockEvents: true });
localStorage.removeItem("fuyu-collapsed-items");

const registry = windowSlots("island");
const AlicePage = () => <div className="test-alice-approval-page">Alice Approval Page</div>;
registry.add(
  "island.page/v1",
  { id: "alice-approval", component: AlicePage, title: { "zh-CN": "审批", en: "Approval" } },
  "@alice/alerts",
  { external: true },
);

const noticeSlot = defineSlot<object, IslandNoticeMeta<object>>("island.notice/v1");
const BuiltinReminderNotice = () => <span className="test-builtin-reminder">内置待办提醒：提交周报</span>;
const BuiltinReminderActions = () => null;
noticeSlot.add({ id: "reminder", order: 60, component: BuiltinReminderNotice, actions: BuiltinReminderActions }, "timer");

const FEATURES: IslandFeatures = {
  todo: true, music: false, clipboard: false, shelf: false, qq: false, wechat: false,
  qqMail: false, agents: true, translation: false, calendar: false, screenshots: false, timer: false,
};
const settings = normalizeSettings({ islandMotion: "none" });
const noop = () => {};
const emptyHints: FirstHintsController = { current: null, dismiss: noop, turnOff: noop, hold: noop, release: noop };
const host = createInterruptMockHost();

let setAppLocale: (locale: LocaleCode) => void = noop;
let setAppMode: (mode: IslandMode) => void = noop;
let setAppPage: (page: IslandPage) => void = noop;
let setBarWidth: (width: number) => void = noop;
let setBuiltinReminder: (on: boolean) => void = noop;
let readAppState: () => { mode: IslandMode; page: IslandPage } = () => ({ mode: "collapsed", page: "todo" });

function NotchWingsPreview() {
  const activeAlert = useActiveAlert();
  if (!activeAlert) return null;
  return (
    <div className="test-notch-wings" style={{ display: "flex", alignItems: "center", width: 280, padding: "4px 10px", background: "#000", borderRadius: 14, color: "#fff", gap: 16 }}>
      <div className="test-notch-wing-left" style={{ flex: 1, minWidth: 0, overflow: "hidden" }}>
        <NotchAlertLeading alert={activeAlert} sources={{}} />
      </div>
      <div style={{ width: 72, flex: "0 0 72px", height: 18, background: "#000", borderRadius: 8 }} />
      <div className="test-notch-wing-right" style={{ flex: 1, minWidth: 0, overflow: "hidden", display: "flex", justifyContent: "flex-end" }}>
        <NotchAlertTrailing alert={activeAlert} sources={{}} />
      </div>
    </div>
  );
}

function BuiltinReminderRunner({ active }: { active: boolean }) {
  useIslandContributions("timer", "test-reminder", active ? [{ kind: "notice", item: "reminder", measure: "内置待办提醒" }] : []);
  return null;
}

function HarnessBody({ width }: { width: number }) {
  const { setLocale } = useLocale();
  setAppLocale = setLocale;
  const [mode, setMode] = useState<IslandMode>("collapsed");
  const [page, setPage] = useState<IslandPage>("todo");
  const [reminderOn, setReminderOn] = useState(false);
  setAppMode = setMode;
  setAppPage = setPage;
  setBuiltinReminder = setReminderOn;
  readAppState = () => ({ mode, page });

  const contributed = useIslandContributed();
  const notice = useIslandNotice({ firstHints: emptyHints });
  const grow = notice ? (notice.grow ?? null) : contributed.summaryGrow;
  const collapsedHeight = grow ? grow.height : 38;
  const collapsedWidth = width + (grow ? Math.min(80, grow.width) : 0);

  return (
    <div
      className="stage"
      style={
        {
          position: "relative",
          width: Math.max(collapsedWidth, 560),
          minHeight: mode === "expanded" ? 280 : collapsedHeight + 24,
          "--collapsed-island-width": `${collapsedWidth}px`,
          "--collapsed-island-height": `${collapsedHeight}px`,
          "--expanded-island-width": "520px",
          "--expanded-island-height": "240px",
          "--island-shell-width": mode === "expanded" ? "520px" : `${collapsedWidth}px`,
          "--island-shell-height": mode === "expanded" ? "240px" : `${collapsedHeight}px`,
          "--island-shell-fill": "#111318",
          "--island-pulse-color": "#4ade80",
          "--island-pulse-glow-color": "rgba(74, 222, 128, 0.55)",
          "--island-pulse-brightness": "1",
        } as CSSProperties
      }
    >
      <BuiltinReminderRunner active={reminderOn} />
      <IslandSurfaceRunner
        mode={mode}
        page={page}
        openEnabledPage={(target) => {
          setPage(target as IslandPage);
          setMode("expanded");
        }}
        collapseIsland={() => setMode("collapsed")}
      />
      <IslandShell
        mode={mode} page={page}
        popup={mode === "expanded" && contributed.popups.get(page)?.open === true}
        appearanceMode="classic" nativeGlassState="disabled"
        isTucked={false} isDetached={true} showTitle={false} showCollapsedText={true}
        features={FEATURES} notice={notice}
        onOpenPage={(target) => { setPage(target); setMode("expanded"); }}
        onPageChange={setPage} onWindowDragStart={noop} onCollapse={() => setMode("collapsed")}
        onResetPosition={noop} minimizesToTray onMinimize={noop} onOpenSettings={noop}
        onOpenTranslator={null} onTuck={noop} onReveal={noop}
        pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}
      >
        <IslandPages page={page} mode={mode} settings={settings} features={FEATURES} />
      </IslandShell>
      <NotchWingsPreview />
    </div>
  );
}

function Harness() {
  const [width, setWidth] = useState(300);
  setBarWidth = setWidth;
  return (
    <I18nProvider>
      <HarnessBody width={width} />
    </I18nProvider>
  );
}

const messages: string[] = [];
const check = (condition: unknown, label: string) => {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
};
const results = document.getElementById("results")!;
const rootEl = document.getElementById("app")!;

async function emitSnapshot(next: IslandSurfaceSnapshot) {
  await act(async () => {
    host.publish(next);
    await new Promise((resolve) => setTimeout(resolve, 40));
  });
}

try {
  localStorage.removeItem("fuyu-plugin-surface-prefs");
  localStorage.setItem("fuyu-locale", "zh-CN");
  await preloadI18n("zh-CN", "island");
  await preloadI18n("en", "island");
  savePluginSurfacePref("@alice/alerts", { urgentPage: true, status: true });
  notifyPluginSurfacePrefsChanged();

  await act(async () => {
    createRoot(rootEl).render(<StrictMode><Harness /></StrictMode>);
    await new Promise((resolve) => setTimeout(resolve, 50));
  });

  const now = Date.now();
  await emitSnapshot({
    plugins: [
      basePluginEntry("@alice/alerts", {
        banner: {
          id: "deploy-zh",
          title: "生产环境部署已就绪并且等待人工确认发布",
          body: "版本 v0.3.19 构建与校验已全部通过，可以立即发布。",
          icon: "rocket",
          tone: "success",
          grow: "medium",
          actions: [
            { id: "publish", label: "发布", command: "deploy.publish", tone: "primary" },
            { id: "logs", label: "日志", command: "deploy.logs", tone: "default" },
          ],
          updatedAt: now,
          expiresAt: now + 60_000,
        },
        status: { state: "attention", label: "等待部署确认", priority: 70, blink: true, updatedAt: now, expiresAt: now + 60_000 },
      }),
    ],
    demotions: {},
    dnd: false,
    at: now,
  });

  const bannerEl = rootEl.querySelector<HTMLElement>(".plugin-surface-banner")!;
  const barEl = rootEl.querySelector<HTMLElement>(".island__collapsed")!;
  check(Boolean(bannerEl) && bannerEl.dataset.bannerGrow === "medium", "Renders unified banner with medium grow tier in zh-CN");
  check(Boolean(bannerEl.querySelector('[data-plugin-source="@alice/alerts"]')), "Banner shows explicit plugin origin badge");
  check(bannerEl.getBoundingClientRect().right <= barEl.getBoundingClientRect().right + 1, "Banner stays inside narrow collapsed bar");

  const publishBtn = rootEl.querySelector<HTMLButtonElement>('[data-banner-action="publish"]')!;
  const closeBtn = rootEl.querySelector<HTMLButtonElement>('[data-banner-dismiss="@alice/alerts"]')!;
  check(Boolean(publishBtn) && Boolean(closeBtn), "Renders banner action buttons and dismiss button");
  check(closeBtn.getBoundingClientRect().right <= barEl.getBoundingClientRect().right + 1, "Banner buttons do not overflow narrow bar");

  const statusDot = rootEl.querySelector<HTMLElement>('.island__pulse--plugin[data-status-source="plugin"]')!;
  check(Boolean(statusDot) && statusDot.dataset.statusPlugin === "@alice/alerts", "Renders distinct plugin status light with plugin origin metadata");
  check(statusDot.dataset.statusBlink === undefined, "Plugin status light stays steady without elevated opt-in");

  await act(async () => {
    setBuiltinReminder(true);
    await new Promise((resolve) => setTimeout(resolve, 30));
  });
  check(Boolean(rootEl.querySelector(".test-builtin-reminder")), "Built-in reminder takes priority over plugin banner");
  check(rootEl.querySelector(".plugin-surface-banner") === null, "Plugin banner does not cover built-in reminder");
  check(barEl.getBoundingClientRect().height <= 42, "Plugin banner grow does not expand built-in reminder height");

  await act(async () => {
    setBuiltinReminder(false);
    await new Promise((resolve) => setTimeout(resolve, 30));
  });

  await act(async () => {
    rootEl.querySelector<HTMLButtonElement>('[data-banner-action="publish"]')!.click();
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  check(host.commandLog.some((e) => e.plugin === "@alice/alerts" && e.command === "deploy.publish"), "Clicking banner action triggers declared plugin command");
  check(host.feedbackLog.some((e) => e.plugin === "@alice/alerts" && e.kind === "action"), "Clicking banner action reports action feedback");

  await act(async () => {
    rootEl.querySelector<HTMLButtonElement>('[data-banner-dismiss="@alice/alerts"]')!.click();
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  check(host.feedbackLog.some((e) => e.plugin === "@alice/alerts" && e.kind === "dismiss" && e.target === "banner"), "Clicking banner close reports banner dismissal");

  await act(async () => {
    setAppLocale("en");
    setBarWidth(280);
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  await emitSnapshot({
    plugins: [
      basePluginEntry("@alice/alerts", {
        wings: { left: { icon: "sparkles", tone: "info" }, right: { text: "82%" }, label: "Sync 82%", updatedAt: now + 100, expiresAt: now + 60_000 },
      }),
    ],
    demotions: {},
    dnd: false,
    at: now + 100,
  });

  const popupWings = rootEl.querySelector<HTMLElement>(".plugin-surface-wing-popup")!;
  const wingsBar = rootEl.querySelector<HTMLElement>(".island__collapsed")!;
  const notchLeft = rootEl.querySelector<HTMLElement>(".test-notch-wing-left .plugin-surface-wing-wrap")!;
  const notchRight = rootEl.querySelector<HTMLElement>(".test-notch-wing-right .plugin-surface-wing")!;
  check(Boolean(popupWings) && popupWings.textContent?.includes("82%"), "Renders flashWings fallback popup on non-notch collapsed bar");
  check(Boolean(popupWings.querySelector('[data-plugin-source="@alice/alerts"]')), "Non-notch wings fallback popup shows plugin origin badge");
  check(popupWings.getBoundingClientRect().right <= wingsBar.getBoundingClientRect().right + 1, "Non-notch wings popup stays inside narrow bar");
  check(Boolean(notchLeft?.querySelector('[data-plugin-wing-mark="true"]')) && Boolean(notchRight) && notchRight.textContent?.includes("82%"), "Renders flashWings plugin mark and value in notch wings");
  check(
    notchRight.getBoundingClientRect().right <= rootEl.querySelector<HTMLElement>(".test-notch-wings")!.getBoundingClientRect().right + 1,
    "Notch right wing stays inside wing bounds",
  );

  await emitSnapshot({
    plugins: [
      basePluginEntry("@alice/alerts", {
        pageRequest: { page: "agents", urgent: true, reason: "Spoof built-in page", updatedAt: now + 200, expiresAt: now + 60_000 },
      }),
    ],
    demotions: {},
    dnd: false,
    at: now + 200,
  });
  check(readAppState().mode === "collapsed", "Rejects foreign/built-in pageRequest without expanding island");

  const pageDismissBefore = host.feedbackLog.filter((e) => e.kind === "dismiss" && e.target === "pageRequest").length;
  await emitSnapshot({
    plugins: [
      basePluginEntry("@alice/alerts", {
        pageRequest: { page: "alice-approval", urgent: true, reason: "Confirm production release", updatedAt: now + 300, expiresAt: now + 60_000 },
      }),
    ],
    demotions: {},
    dnd: false,
    at: now + 300,
  });
  check(readAppState().mode === "expanded" && readAppState().page === "alice-approval", "Urgent requestPage expands island to the plugin's own page");
  check(Boolean(rootEl.querySelector(".test-alice-approval-page")), "Plugin approval page content renders inside expanded island");
  const pageDismissOnOpen = host.feedbackLog.filter((e) => e.kind === "dismiss" && e.target === "pageRequest").length;
  check(pageDismissOnOpen === pageDismissBefore, "Opening urgent page does not falsely report pageRequest dismissal");

  await act(async () => {
    setAppMode("collapsed");
    setAppPage("todo");
    setBarWidth(300);
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  const pageDismissAfterClose = host.feedbackLog.filter((e) => e.kind === "dismiss" && e.target === "pageRequest").length;
  check(pageDismissAfterClose === pageDismissBefore + 1, "Collapsing island after urgent page lands reports pageRequest dismissal once");

  await emitSnapshot({
    plugins: [
      basePluginEntry("@alice/alerts", {
        banner: {
          id: "deploy-en",
          title: "Release v0.3.19 ready for final sign-off",
          body: "All checks passed across Windows and macOS.",
          icon: "rocket",
          tone: "info",
          grow: "large",
          actions: [{ id: "ship", label: "Ship", command: "deploy.publish", tone: "primary" }],
          updatedAt: now + 400,
          expiresAt: now + 120_000,
        },
        status: { state: "running", label: "Release pipeline active", priority: 50, updatedAt: now + 400, expiresAt: now + 120_000 },
      }),
    ],
    demotions: {},
    dnd: false,
    at: now + 400,
  });
  const enBanner = rootEl.querySelector<HTMLElement>(".plugin-surface-banner")!;
  check(enBanner.dataset.bannerGrow === "large", "Renders large banner tier in English locale");
  check(enBanner.getBoundingClientRect().right <= rootEl.querySelector<HTMLElement>(".island__collapsed")!.getBoundingClientRect().right + 1, "English large banner stays inside narrow bar");

  document.documentElement.dataset.testResult = "passed";
  results.dataset.result = "passed";
  results.textContent = [...messages, `ALL PASS (${messages.length})`].join("\n");
} catch (error) {
  document.documentElement.dataset.testResult = "failed";
  results.dataset.result = "failed";
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
}
