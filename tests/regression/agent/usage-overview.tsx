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
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import { DEFAULT_USAGE_VIEW, type AgentUsages } from "../../../src/desktop/ui/features/agent-status/usage";
import { applyDocumentSkin } from "../../../src/desktop/ui/lib/theme/useWindowSkin";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });

const params = new URLSearchParams(location.search);
const isOnyx = params.get("skin") === "onyx";
applyDocumentSkin(isOnyx ? "onyx" : "default");

const now = Date.now();
const MINUTE = 60_000;
const DAY = 86_400_000;

mockIPC((command) => {
  if (command === "list_agent_effort_labels") return {};
  if (command === "get_agent_host_icon") return null;
  if (command === "focus_agent_window") return true;
  return null;
}, { shouldMockEvents: true });

const USAGES: AgentUsages = {
  claude: {
    updatedAt: now - 2 * MINUTE,
    plan: "Max",
    fiveHour: { name: "", used: 92, resetsAt: now + 90 * MINUTE },
    sevenDay: { name: "", used: 40, resetsAt: now + 4 * DAY },
    models: [],
  },
  codex: {
    updatedAt: now - 2 * MINUTE,
    plan: "Plus",
    fiveHour: null,
    sevenDay: { name: "", used: 24, resetsAt: now + 3 * DAY },
    models: [],
  },
  others: {
    antigravity: {
      updatedAt: now - 2 * MINUTE,
      plan: "Pro",
      fiveHour: { name: "", used: 42, resetsAt: now + 180 * MINUTE },
      sevenDay: { name: "", used: 18, resetsAt: now + 5 * DAY },
      models: [{ name: "3p5h", used: 36, resetsAt: now + 180 * MINUTE }],
    },
    cursor: {
      updatedAt: now - 2 * MINUTE,
      plan: "Pro",
      fiveHour: null,
      sevenDay: null,
      models: [{ name: "month", used: 26, resetsAt: now + 12 * DAY }],
    },
    kimi: {
      updatedAt: now - 2 * MINUTE,
      plan: null,
      fiveHour: { name: "", used: 58, resetsAt: now + 120 * MINUTE },
      sevenDay: { name: "", used: 78, resetsAt: now + 2 * DAY },
      models: [],
    },
    glm: {
      updatedAt: now - 2 * MINUTE,
      plan: null,
      fiveHour: null,
      sevenDay: null,
      models: [],
    },
  },
  credits: {
    dsh: {
      provider: "dsh",
      updatedAt: now - 2 * MINUTE,
      source: "dshApi",
      available: true,
      credits: null,
      wallets: [{ currency: "CNY", total: "68.40", toppedUp: "68.40", granted: "0.00" }],
      error: null,
    },
  },
  readAt: now,
};

const SESSIONS: AgentSessionSummary[] = [
  {
    provider: "codex", sessionId: "ov-1", cwd: "E:\\Projects\\fuyu", title: "用量总览验证会话",
    model: "gpt-5.4", effort: "high", phase: "running", updatedAt: now - 15_000, turnStartedAt: now - 90_000,
    permissionMode: "default", host: null, lastMessage: "正在检查各家额度环", contextTokens: 64_000, contextPercent: 32,
  },
];

const FEATURES = {
  todo: true, music: false, clipboard: true, shelf: false,
  qq: false, wechat: false, qqMail: false, agents: true,
  translation: true, calendar: false, screenshots: false, timer: false,
};

function Fixture() {
  return (
    <div className="usage-stage" style={{ "--expanded-island-width": "560px", "--expanded-island-height": "440px", "--island-corner-radius-size": "25" } as CSSProperties}>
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
          showUsage={true}
          usages={USAGES}
          usageView={{ ...DEFAULT_USAGE_VIEW, show: "remaining", onChange: () => {} }}
        />
      </IslandShell>
    </div>
  );
}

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

async function openOverview() {
  if (isOnyx) {
    const trigger = await until(() => document.querySelector<HTMLButtonElement>(".agent-usage__overview-trigger"));
    check(Boolean(trigger), "曜石风格下顶部用量栏提供总览入口按钮");
    await act(async () => { trigger!.click(); });
  } else {
    check(!document.querySelector(".agent-usage__overview-trigger"), "标准风格下用量栏不额外插入曜石按钮");
    const menuBtn = await until(() => document.querySelector<HTMLButtonElement>(".agent-usage__menu-button"));
    await act(async () => { menuBtn!.click(); });
    const item = await until(() =>
      [...document.querySelectorAll<HTMLButtonElement>(".row-menu [role='menuitem']")].find((node) => node.textContent?.includes("用量总览")),
    );
    check(Boolean(item), "标准风格下额度菜单提供「用量总览」入口");
    await act(async () => { item!.click(); });
  }
}

async function runChecks() {
  try {
    await until(() => Boolean(document.querySelector(".agent-usage-box")), 5000);
    await openOverview();

    const cards = await until(() => {
      const found = [...document.querySelectorAll<HTMLElement>(".usage-overview__card")];
      return found.length === 6 ? found : null;
    }, 5000);
    check(cards && cards.length === 6, "显示全部 6 家有数据来源，无数据的 GLM 不出卡");
    check(!document.querySelector('[data-source="glm"]'), "空数据的 GLM 不渲染卡片");

    const bySource = (source: string) => document.querySelector<HTMLElement>(`.usage-overview__card[data-source="${source}"]`)!;
    check(bySource("codex").dataset.cardKind === "single" && bySource("codex").textContent?.includes("76%"), "Codex 单窗口显示大圆环与剩余 76%");
    check(bySource("cursor").dataset.cardKind === "single" && bySource("cursor").textContent?.includes("74%"), "Cursor 月度单窗口显示单环与剩余 74%");
    check(bySource("claudeCode").dataset.cardKind === "concentric" && bySource("claudeCode").querySelectorAll(".mini-ring__arc").length === 2, "Claude Code 5h + 周显示同心双环");
    check(bySource("kimi").dataset.cardKind === "concentric" && bySource("kimi").querySelectorAll(".usage-overview__dot").length === 2, "Kimi 5h + 周显示双色点图例");
    check(bySource("antigravity").dataset.cardKind === "dual" && bySource("antigravity").querySelectorAll(".mini-ring").length === 2, "Antigravity 按模型分组显示两环");
    const dshText = bySource("dsh").textContent ?? "";
    check(bySource("dsh").dataset.cardKind === "balance" && dshText.includes("68.40") && dshText.includes("CNY") && dshText.includes("账户余额"), "DeepSeek 钱包余额显示大数字、币种与账户余额");

    const claudeArcs = [...bySource("claudeCode").querySelectorAll<SVGCircleElement>(".mini-ring__arc")];
    const kimiArcs = [...bySource("kimi").querySelectorAll<SVGCircleElement>(".mini-ring__arc")];
    const okStroke = getComputedStyle(claudeArcs[0]).stroke;
    const dangerStroke = getComputedStyle(claudeArcs[1]).stroke;
    const warnStroke = getComputedStyle(kimiArcs[0]).stroke;
    check(new Set([okStroke, warnStroke, dangerStroke]).size === 3, `绿黄红三档阈值配色各异：ok=${okStroke} / warn=${warnStroke} / danger=${dangerStroke}`);

    const cardStyle = getComputedStyle(bySource("codex"));
    check(cardStyle.padding === "16px", `数据卡内边距为 16px：${cardStyle.padding}`);
    if (isOnyx) check(cardStyle.borderRadius === "18px", `曜石数据卡圆角 18px：${cardStyle.borderRadius}`);

    const backBtn = document.querySelector<HTMLButtonElement>(".usage-overview__back")!;
    await act(async () => { backBtn.click(); });
    await until(() => Boolean(document.querySelector(".agent-usage-box")));
    check(true, "点击返回回到会话列表");

    await openOverview();
    await until(() => document.querySelectorAll(".usage-overview__card").length === 6);

    const overview = document.querySelector<HTMLElement>(".agent-usage-overview")!;
    check(overview.scrollWidth <= overview.clientWidth, "用量总览无横向溢出");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
    console.error(error);
  }
}

const automated = new URLSearchParams(location.search).has("test");
if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  await openOverview();
  results.textContent = isOnyx ? "演示：曜石风格用量总览。加 ?test=1 运行检查。" : "演示：标准风格用量总览。加 ?test=1 运行检查。";
}
