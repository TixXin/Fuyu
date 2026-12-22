import { act, StrictMode, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/island/IslandApp.css";
import "../../../src/desktop/ui/windows/island/IslandTopEdge.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import type { AgentSessionView } from "../../../src/desktop/ui/features/agent-status/agentSettings";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import type { SessionRemoval } from "../../../src/desktop/ui/features/agent-status/useHiddenSessions";
import { applyDocumentSkin } from "../../../src/desktop/ui/lib/theme/useWindowSkin";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
applyDocumentSkin("onyx");

const now = Date.now();
Date.now = () => now;
const MINUTE = 60_000;

mockIPC((command) => {
  if (command === "list_agent_effort_labels") return { claudeCode: { medium: "xhigh", high: "max" } };
  if (command === "get_agent_hooks_state") return { claudeCode: "current", codex: "current", scriptsOutdated: false };
  if (command === "get_agent_host_icon") return null;
  if (command === "focus_agent_window") return true;
  return null;
}, { shouldMockEvents: true });

const SESSIONS: AgentSessionSummary[] = [
  {
    provider: "codex", sessionId: "thinking-1", cwd: "E:\\Projects\\fuyu-api", title: "设计刘海与胶囊外形",
    model: "gpt-5.4", effort: "high", phase: "running", updatedAt: now - 12_000, turnStartedAt: null,
    permissionMode: "default", host: null, lastMessage: null, lastPrompt: "把外壳做成刘海和浮动胶囊两种外形",
    contextTokens: 42_000, contextPercent: 21,
    todos: { done: 2, total: 5, current: "核对玻璃细边" },
  },
  {
    provider: "claudeCode", sessionId: "working-1", cwd: "E:\\Projects\\onyx-web", title: "运行定向回归页检查",
    model: "Opus 5.5", effort: "medium", phase: "running", updatedAt: now - 6_000, turnStartedAt: null,
    permissionMode: "bypass", host: null, currentTool: { name: "Bash", detail: "pnpm test:changed --since c6ada06d7" },
    lastMessage: "正在运行改动关联的回归页检查", contextTokens: 152_000, contextPercent: 76,
    subagentList: [
      { id: "sub-1", description: "核对浅色对比度", agentType: "Explore", currentTool: { name: "Read", detail: "tokens.css" }, startedAt: null, updatedAt: now - 4_000, background: true, depth: 1 },
    ],
  },
  {
    provider: "claudeCode", sessionId: "waiting-1", cwd: "E:\\Projects\\docs-site", title: "等待确认发布脚本权限",
    model: "Opus 5.5", effort: "high", phase: "waiting", updatedAt: now - 45_000, turnStartedAt: null,
    permissionMode: "default", host: null, currentTool: { name: "Bash", detail: "git commit -m 'feat(agent-status): skin views'" },
    lastMessage: null, contextTokens: 186_000, contextPercent: 93,
  },
  {
    provider: "claudeCode", sessionId: "failed-1", cwd: "E:\\Projects\\data-sync", title: "同步上游接口改动失败",
    model: "Sonnet 5.5", effort: null, phase: "failed", updatedAt: now - 3 * MINUTE, turnStartedAt: null,
    permissionMode: "default", host: null, lastMessage: "API Error: 529 overloaded",
  },
  {
    provider: "codex", sessionId: "completed-1", cwd: "E:\\Projects\\shader-lab", title: "完成设置页索引生成",
    model: "gpt-5.4", effort: null, phase: "completed", updatedAt: now - 12 * MINUTE, turnStartedAt: null,
    permissionMode: "auto", host: null, lastMessage: "searchIndex.json 已更新", contextTokens: 64_000, contextPercent: 32,
  },
];

const FEATURES = {
  todo: true, music: false, clipboard: true, shelf: false,
  qq: false, wechat: false, qqMail: false, agents: true,
  translation: true, calendar: false, screenshots: false, timer: false,
};

const VIEWS: readonly AgentSessionView[] = ["minimal", "split", "bento", "projects"];

const ALL_VIEWS: readonly AgentSessionView[] = ["focused", ...VIEWS];
const REMOVAL: SessionRemoval = { remove: () => {}, removed: null, undo: () => {} };

function Fixture({ views = VIEWS, removal }: { views?: readonly AgentSessionView[]; removal?: SessionRemoval }) {
  return (
    <>
      {views.map((view) => (
        <div
          key={view}
          className="onyx-view-stage"
          data-onyx-view={view}
          style={{ "--expanded-island-width": "580px", "--expanded-island-height": "480px", "--island-corner-radius-size": "25" } as CSSProperties}
        >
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
              view={view}
              showElapsed={false}
              showModel={true}
              showActivity={true}
              expandChildren={view === "minimal"}
              removal={removal}
            />
          </IslandShell>
        </div>
      ))}
    </>
  );
}

const automated = new URLSearchParams(location.search).has("test");
await act(async () => {
  createRoot(document.getElementById("fixture")!).render(
    <StrictMode>
      <I18nProvider>
        {automated ? <Fixture /> : <Fixture views={ALL_VIEWS} removal={REMOVAL} />}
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

const stageOf = (view: AgentSessionView) => document.querySelector<HTMLElement>(`[data-onyx-view="${view}"]`)!;

const FADES_ON_HOVER = ".agent-session__time, .agent-session__agent, .agent-split__right";

function coveredByRowButtons(row: HTMLElement) {
  const buttons = [...row.querySelectorAll<HTMLElement>(":scope > .agent-session__archive, :scope > .agent-session__more .island-list-icon-button")];
  const boxes = buttons.map((button) => button.getBoundingClientRect());
  const visible = [...row.querySelectorAll<HTMLElement>("span, i, small, strong")].filter((el) =>
    !el.closest(`${FADES_ON_HOVER}, .agent-session__more`)
    && (el.classList.contains("onyx-card__pipe") || [...el.childNodes].some((node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim())));
  return visible.filter((el) => {
    const rect = el.getBoundingClientRect();
    return rect.width > 0 && boxes.some((box) => rect.right > box.left - 2 && rect.left < box.right && rect.bottom > box.top + 2 && rect.top < box.bottom - 2);
  }).map((el) => el.className || el.tagName);
}

async function checkRowButtons() {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  await act(async () => root.render(<I18nProvider><Fixture views={ALL_VIEWS} removal={REMOVAL} /></I18nProvider>));
  try {
    await until(() => ALL_VIEWS.every((view) => host.querySelectorAll(`[data-onyx-view="${view}"] .agent-session__archive`).length >= 5), 5000);
    for (const view of ALL_VIEWS) {
      const rows = [...host.querySelectorAll<HTMLElement>(`[data-onyx-view="${view}"] li:has(> .agent-session__more)`)];
      const covered = [...new Set(rows.flatMap(coveredByRowButtons))];
      const sizes = new Set(rows.flatMap((row) => [...row.querySelectorAll<HTMLElement>(":scope > .agent-session__archive, :scope > .agent-session__more button")].map((el) => el.offsetWidth)));
      check(covered.length === 0 && sizes.size === 1, `${view}：悬浮时更多和归档按钮一样大，不压住行里的字（${covered.join(", ") || "无"}；宽 ${[...sizes].join(" / ")}）`);
    }
  } finally {
    await act(async () => root.unmount());
    host.remove();
  }
}

async function runChecks() {
  try {
    await until(() => VIEWS.every((view) => stageOf(view).querySelectorAll("[data-session-key]").length >= 5), 5000);
    check(document.documentElement.dataset.skin === "onyx", "页面根元素挂上了 data-skin=onyx");

    const minimal = stageOf("minimal");
    const minimalWaiting = minimal.querySelector<HTMLElement>('[data-session-key="claudeCode:waiting-1"] .agent-minimal__row')!;
    const minimalFailed = minimal.querySelector<HTMLElement>('[data-session-key="claudeCode:failed-1"] .agent-minimal__row')!;
    const minimalThinking = minimal.querySelector<HTMLElement>('[data-session-key="codex:thinking-1"] .agent-minimal__row')!;
    const minimalWorking = minimal.querySelector<HTMLElement>('[data-session-key="claudeCode:working-1"] .agent-minimal__row')!;
    const minimalBorders = [minimalThinking, minimalWorking, minimalWaiting, minimalFailed].map((el) => getComputedStyle(el).borderColor);
    check(new Set(minimalBorders).size === 4, `极简清单：思考/工作/等待/失败四态各有状态描边（${minimalBorders.join(" / ")}）`);
    check(getComputedStyle(minimalWaiting).borderRadius === "10px" && getComputedStyle(minimalWaiting, "::before").content === "none", "极简清单：等待行圆角 10px 且去掉标准左色条");
    check(getComputedStyle(minimalFailed, "::before").content === "none", "极简清单：失败行去掉标准左色条");

    const split = stageOf("split");
    check(getComputedStyle(split.querySelector(".agent-view--split")!).display === "grid", "双栏工作台：保留左右分栏布局");
    const splitSelected = split.querySelector<HTMLElement>(".agent-split__item--selected")!;
    check(getComputedStyle(splitSelected, "::before").content === "none" && getComputedStyle(splitSelected).borderRadius === "10px", "双栏工作台：选中项用圆角 10px 状态描边替代标准左色条");
    const splitWaiting = split.querySelector<HTMLElement>('[data-session-key="claudeCode:waiting-1"] .agent-split__item')!;
    const splitFailed = split.querySelector<HTMLElement>('[data-session-key="claudeCode:failed-1"] .agent-split__item')!;
    check(
      getComputedStyle(splitWaiting).borderColor !== getComputedStyle(splitFailed).borderColor,
      `双栏工作台：等待与失败行带不同状态色描边（${getComputedStyle(splitWaiting).borderColor} / ${getComputedStyle(splitFailed).borderColor}）`,
    );
    const splitBadge = split.querySelector<HTMLElement>(".agent-split__badge")!;
    check(splitBadge.dataset.onyxState === "waiting" && getComputedStyle(splitBadge).borderTopWidth === "1px", "双栏工作台：右栏状态胶囊按曜石状态着色并带细描边");

    const bento = stageOf("bento");
    check(getComputedStyle(bento.querySelector(".agent-sessions__list--bento")!).gridTemplateColumns.split(" ").length === 2, "便当视图：保留双列卡片布局");
    const bentoCards = {
      thinking: bento.querySelector<HTMLElement>('[data-session-key="codex:thinking-1"] .agent-card')!,
      working: bento.querySelector<HTMLElement>('[data-session-key="claudeCode:working-1"] .agent-card')!,
      waiting: bento.querySelector<HTMLElement>('[data-session-key="claudeCode:waiting-1"] .agent-card')!,
      failed: bento.querySelector<HTMLElement>('[data-session-key="claudeCode:failed-1"] .agent-card')!,
      completed: bento.querySelector<HTMLElement>('[data-session-key="codex:completed-1"] .agent-card')!,
    };
    const bentoBorders = Object.values(bentoCards).map((el) => getComputedStyle(el).borderColor);
    check(new Set(bentoBorders).size === 5, `便当视图：五态卡片描边色各不相同（${bentoBorders.join(" / ")}）`);
    check(
      Object.values(bentoCards).every((el) => getComputedStyle(el).borderRadius === "17px" && getComputedStyle(el).boxShadow.includes("inset")),
      "便当视图：卡片为圆角 17px 且带曜石玻璃细边阴影",
    );

    const projects = stageOf("projects");
    check(projects.querySelectorAll(".agent-projects__head").length === 5, "项目指挥台：保留按项目分组结构");
    const projectItems = {
      thinking: projects.querySelector<HTMLElement>('li[data-session-key="codex:thinking-1"]')!,
      working: projects.querySelector<HTMLElement>('li[data-session-key="claudeCode:working-1"]')!,
      waiting: projects.querySelector<HTMLElement>('li[data-session-key="claudeCode:waiting-1"]')!,
      failed: projects.querySelector<HTMLElement>('li[data-session-key="claudeCode:failed-1"]')!,
      completed: projects.querySelector<HTMLElement>('li[data-session-key="codex:completed-1"]')!,
    };
    const projectBorders = Object.values(projectItems).map((el) => getComputedStyle(el).borderLeftColor);
    check(new Set(projectBorders).size === 5, `项目指挥台：五态会话行均带对应曜石状态色描边（${projectBorders.join(" / ")}）`);

    const contextValue = minimal.querySelector<HTMLElement>(".agent-context__value")!;
    check(getComputedStyle(contextValue).fontVariantNumeric.includes("tabular-nums"), "上下文百分比数字启用 tabular-nums");

    check(
      VIEWS.every((view) => {
        const panel = stageOf(view).querySelector<HTMLElement>(".agent-sessions")!;
        return panel.scrollWidth <= panel.clientWidth;
      }),
      "四种视图在曜石风格下均无横向溢出",
    );
    if (automated) await checkRowButtons();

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
  results.textContent = "演示：曜石风格下的聚焦、极简清单、双栏工作台、便当卡片、项目指挥台五种视图。加 ?test=1 运行检查。";
}
