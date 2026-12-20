import { act, StrictMode, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/island/IslandApp.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import type { AgentSessionSummary, AgentUsage } from "../../../src/desktop/ui/features/agent-status/api";
import { CompactUsageBar } from "../../../src/desktop/ui/features/claude-usage/CompactUsageBar";
import { COMPACT_USAGE_BAR_WIDTH, pickCompactUsageBar } from "../../../src/desktop/ui/features/claude-usage/compactBar";
import { ClaudeUsageGauge } from "../../../src/desktop/ui/features/claude-usage/ClaudeUsageGauge";
import { CLAUDE_USAGE_GAUGE_WIDTH, USAGE_PROVIDERS } from "../../../src/desktop/ui/features/claude-usage/usageRing";
import { applyDocumentSkin } from "../../../src/desktop/ui/lib/theme/useWindowSkin";
import { useFixtureLines } from "../shared/islandLines";
import { until } from "../shared/pollUntil";
import type { PluginNotificationsController } from "../../../src/desktop/ui/features/messages/island/usePluginNotifications";
import { useQQNotifications } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import { useWeChatReminders } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import { useMail } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import { useLatestMessagePreview } from "../../../src/desktop/ui/features/messages/island/useLatestMessagePreview";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
applyDocumentSkin("onyx");

const NO_PLUGIN_NOTIFICATIONS: PluginNotificationsController = { notification: null, dismiss: () => {}, runAction: () => {}, post: () => {} };
const now = Date.now();
const MINUTE = 60_000;
const USAGE: AgentUsage = {
  updatedAt: now - 2 * MINUTE,
  fiveHour: { name: "", used: 24, resetsAt: now + 180 * MINUTE },
  sevenDay: { name: "", used: 58, resetsAt: now + 4 * 1440 * MINUTE },
  models: [],
  plan: "Pro",
};

mockIPC((command) => {
  if (command === "get_agent_usage") return USAGE;
  if (command === "list_agent_effort_labels") return { claudeCode: { medium: "xhigh", high: "max" } };
  if (command === "get_agent_hooks_state") return { claudeCode: "current", codex: "current", scriptsOutdated: false };
  if (command === "get_qq_mail_state") return [{
    revision: 0, email: "", configured: false, enabled: false, syncing: false,
    status: "disabled", unreadCount: 0, items: [], lastSyncedAt: null, error: null,
  }];
  if (command === "get_agent_host_icon") return null;
  if (command === "focus_agent_window") return true;
  return null;
}, { shouldMockEvents: true });

const SESSIONS: AgentSessionSummary[] = [
  {
    provider: "codex", sessionId: "thinking-1", cwd: "E:\\Projects\\fuyu", title: "设计曜石主题变量表",
    model: "gpt-5.4", effort: "high", phase: "running", updatedAt: now - 12_000, turnStartedAt: now - 95_000,
    permissionMode: "default", host: null, lastMessage: "正在推演深浅两套状态色对比度与玻璃细边参数",
    contextTokens: 42_000, contextPercent: 21,
  },
  {
    provider: "claudeCode", sessionId: "working-1", cwd: "E:\\Projects\\fuyu", title: "运行定向回归页检查",
    model: "Opus 5.5", effort: "medium", phase: "running", updatedAt: now - 6_000, turnStartedAt: now - 140_000,
    permissionMode: "bypass", host: null, currentTool: { name: "Bash", detail: "pnpm test:changed --since 95c933512" },
    lastMessage: null, contextTokens: 128_000, contextPercent: 64,
  },
  {
    provider: "claudeCode", sessionId: "waiting-1", cwd: "E:\\Projects\\fuyu", title: "等待确认发布脚本权限",
    model: "Opus 5.5", effort: "high", phase: "waiting", updatedAt: now - 45_000, turnStartedAt: null,
    permissionMode: "default", host: null, currentTool: { name: "Bash", detail: "git commit -m 'feat(theme): add Onyx'" },
    lastMessage: null,
  },
  {
    provider: "codex", sessionId: "completed-1", cwd: "E:\\Projects\\fuyu", title: "完成设置页索引生成",
    model: "gpt-5.4", effort: null, phase: "completed", updatedAt: now - 12 * MINUTE, turnStartedAt: now - 15 * MINUTE,
    permissionMode: "auto", host: null, lastMessage: "searchIndex.json 已更新",
  },
  {
    provider: "claudeCode", sessionId: "failed-1", cwd: "E:\\Projects\\fuyu", title: "尝试写入受保护路径失败",
    model: "Opus 5.5", effort: null, phase: "failed", updatedAt: now - 25 * MINUTE, turnStartedAt: null,
    permissionMode: "default", host: null, lastMessage: "检查脚本发现未登记颜色字面量",
  },
];

const FEATURES = {
  todo: true, music: false, clipboard: true, shelf: false,
  qq: false, wechat: false, qqMail: false, agents: true,
  translation: true, calendar: false, screenshots: false, timer: false,
};

function Fixture() {
  const qq = useQQNotifications(true);
  const wechat = useWeChatReminders(true);
  const qqMail = useMail(true);
  const preview = useLatestMessagePreview(qq, wechat, qqMail, NO_PLUGIN_NOTIFICATIONS);
  const compactReading = pickCompactUsageBar([{ provider: USAGE_PROVIDERS[0], usage: USAGE }], now, { mode: "always", threshold: 75 });
  const gauges = [
    ...(compactReading ? [{ id: "usage:compact-bar", node: <CompactUsageBar reading={compactReading} now={now} onRefresh={() => {}} /> }] : []),
    { id: "usage:claudeCode", node: <ClaudeUsageGauge provider={USAGE_PROVIDERS[0]} /> },
  ];
  const sideWidth = COMPACT_USAGE_BAR_WIDTH + CLAUDE_USAGE_GAUGE_WIDTH + 12;
  useFixtureLines({
    messages: { qq, wechat, mail: qqMail, plugin: NO_PLUGIN_NOTIFICATIONS, preview },
    agents: null,
    status: { state: "running", label: "2 个 Agent 正在工作" },
    todoTitle: "曜石主题本体",
  });

  return (
    <>
      <div className="onyx-stage onyx-stage--collapsed" style={{ "--collapsed-island-width": `${260 + sideWidth}px`, "--island-corner-radius-size": "25" } as CSSProperties}>
        <IslandShell
          mode="collapsed" page="agents" isTucked={false} isDetached={true} showTitle={false}
          showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled"
          features={FEATURES}
          collapsedSlots={{ gauges, sideWidth }}
          onOpenPage={() => {}} onPageChange={() => {}} onWindowDragStart={() => {}} onCollapse={() => {}}
          onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => {}}
          onOpenTranslator={() => {}} onTuck={() => {}} onReveal={() => {}}
          pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}
        >
          <span />
        </IslandShell>
      </div>
      <div className="onyx-stage onyx-stage--expanded" style={{ "--expanded-island-width": "560px", "--expanded-island-height": "450px", "--island-corner-radius-size": "25" } as CSSProperties}>
        <IslandShell
          mode="expanded" page="agents" isTucked={false} isDetached={true} showTitle={false}
          showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled"
          features={FEATURES} showCollapseButton={true}
          onOpenPage={() => {}} onPageChange={() => {}} onWindowDragStart={() => {}} onCollapse={() => {}}
          onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => {}}
          onOpenTranslator={() => {}} onTuck={() => {}} onReveal={() => {}}
          pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}
        >
          <AgentSessionsPanel
            sort="status"
            sessions={SESSIONS}
            hostDisplay="both"
            view="focused"
            showElapsed={true}
            showModel={true}
            showActivity={true}
          />
        </IslandShell>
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
    await until(() => document.querySelectorAll(".agent-focused__row").length === 5, 5000);
    check(document.documentElement.dataset.skin === "onyx", "页面根元素挂上了 data-skin=onyx");

    const collapsedIsland = document.querySelector<HTMLElement>(".onyx-stage--collapsed .island")!;
    const collapsedStyle = getComputedStyle(collapsedIsland);
    check(collapsedStyle.backgroundColor === "rgb(0, 0, 0)" && collapsedStyle.boxShadow.includes("inset"), "收起岛在曜石下为近黑底与玻璃细边阴影");

    const capsule = document.querySelector<HTMLElement>(".onyx-stage--collapsed .compact-usage-bar")!;
    const capsuleStyle = getComputedStyle(capsule);
    check(capsule.getBoundingClientRect().height >= 24 && capsuleStyle.borderRadius === "30px", `收起条用量胶囊高 ${Math.round(capsule.getBoundingClientRect().height)}px、圆角 ${capsuleStyle.borderRadius}`);

    const expandedIsland = document.querySelector<HTMLElement>(".onyx-stage--expanded .island")!;
    const headerIcons = [...expandedIsland.querySelectorAll<HTMLButtonElement>(".island__header .window-actions .icon-button")];
    check(headerIcons.length > 0 && headerIcons.every((btn) => {
      const box = btn.getBoundingClientRect();
      return Math.round(box.width) === 24 && Math.round(box.height) === 24 && getComputedStyle(btn).borderRadius === "50%";
    }), `展开面板顶栏 ${headerIcons.length} 个图标按钮均为 24px 圆形玻璃按钮`);

    const byKey = (key: string) => document.querySelector<HTMLElement>(`[data-session-key="${key}"] .agent-focused__row`)!;
    const cards = {
      thinking: byKey("codex:thinking-1"),
      working: byKey("claudeCode:working-1"),
      waiting: byKey("claudeCode:waiting-1"),
      completed: byKey("codex:completed-1"),
      failed: byKey("claudeCode:failed-1"),
    };
    const borders = Object.fromEntries(Object.entries(cards).map(([state, el]) => [state, getComputedStyle(el).borderColor]));
    check(Object.values(cards).every((el) => getComputedStyle(el).borderRadius === "17px" && getComputedStyle(el).padding === "11px 12px"), "五种状态的会话行均为圆角 17px、内边距 11×12 的卡片");
    check(new Set(Object.values(borders)).size === 5, `五种状态描边色各不相同：${Object.entries(borders).map(([k, v]) => `${k}=${v}`).join(" / ")}`);

    const timeEl = cards.completed.querySelector<HTMLElement>(".agent-session__time")!;
    check(getComputedStyle(timeEl).fontVariantNumeric.includes("tabular-nums"), "会话页数字启用 tabular-nums");

    const panel = document.querySelector<HTMLElement>(".agent-sessions")!;
    check(panel.scrollWidth <= panel.clientWidth, "曜石会话页无横向溢出");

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
  results.textContent = "演示：曜石皮肤下的收起条（用量胶囊）与展开 Agent 会话页（思考 / 工作 / 等待 / 完成 / 失败）。加 ?test=1 运行检查。";
}
