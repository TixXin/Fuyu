import { act, useState, type ComponentType, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { Context } from "@fuyu/plugin-base";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { DEFAULT_CONFIG, featuresFor, METHODS } from "../../../plugins/v3/official/system-monitor/src/protocol";
import apply from "../../../plugins/v3/official/system-monitor/src/island";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
let awakeNow = true;
let asked = 0;
mockIPC((command) => {
  if (command !== "get_displays_awake") return undefined;
  asked += 1;
  return awakeNow;
}, { shouldMockEvents: true });

const PLUGIN = "@fuyu/system-monitor";
const watching: boolean[] = [];
const latest = () => watching[watching.length - 1];
const held = new Set<string>();
const registry = windowSlots("island");
const state = {
  config: { ...DEFAULT_CONFIG, showOnBar: true },
  platform: "macos",
  features: featuresFor("macos"),
  sample: { cpuPercent: 12, memoryPercent: 40, memoryUsedBytes: 4e9, memoryTotalBytes: 1e10 },
  sampling: true,
  updatedAt: 1,
};
apply({
  host: {
    on: () => () => {},
    call: async (method: string, params?: { active?: boolean }) => {
      if (method === METHODS.watchBar) watching.push(params?.active === true);
      return state;
    },
  },
  services: {
    get: () => ({
      on: (event: string) => {
        held.add(event);
        return () => held.delete(event);
      },
    }),
  },
  effect: () => {},
  slots: {
    add: (slot: "island.collapsed/v1", item: { id: string; component: ComponentType }) => {
      if (slot === "island.collapsed/v1") registry.add(slot, item, PLUGIN, { external: true });
    },
  },
} as unknown as Context);

type View = { mode: "collapsed" | "expanded"; tucked: boolean; side: "left" | null };
let change: (next: Partial<View>) => void = () => {};

function Fixture() {
  const [view, setView] = useState<View>({ mode: "collapsed", tucked: false, side: null });
  change = (next) => setView((current) => ({ ...current, ...next }));
  return (
    <div className="stage" style={{ "--collapsed-island-width": "300px" } as CSSProperties}>
      <IslandShell
        mode={view.mode} page="todo" isTucked={view.tucked} side={view.side} isDetached showTitle={false}
        showCollapsedText appearanceMode="classic" nativeGlassState="disabled"
        features={{ todo: true, music: false, clipboard: false, shelf: false, qq: false, wechat: false, qqMail: false, agents: false, translation: false, calendar: false, screenshots: false, timer: false }}
        onOpenPage={() => {}} onPageChange={() => {}} onWindowDragStart={() => {}} onCollapse={() => {}}
        onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => {}} onOpenTranslator={() => {}} onTuck={() => {}} onReveal={() => {}} pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
        <span>待办清单</span>
      </IslandShell>
    </div>
  );
}

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (ok: unknown, text: string) => {
  if (!ok) throw new Error(text);
  messages.push(`PASS ${text}`);
};
const drawn = () => document.querySelector(".fuyu-sysmon-bar") !== null;
const turn = async (work: () => unknown) => {
  watching.length = 0;
  await act(async () => {
    await work();
    await new Promise((resolve) => setTimeout(resolve, 60));
  });
};
const set = (next: Partial<View>) => turn(() => change(next));
let hidden = false;
Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
const hidePage = (next: boolean) =>
  turn(() => {
    hidden = next;
    document.dispatchEvent(new Event("visibilitychange"));
  });
const displays = (awake: boolean) => turn(() => emit("displays-awake-changed", { awake }));

async function hidesAndReturns(name: string, hide: () => Promise<void>, show: () => Promise<void>) {
  await hide();
  check(watching.length > 0 && latest() === false && !held.has("bar"), `${name}：监控不再按收起条采样`);
  await show();
  check(watching.filter(Boolean).length === 1 && latest() === true && held.has("bar") && drawn(), `${name}之后露出来：马上要一次新读数`);
}

try {
  await turn(() => createRoot(document.getElementById("fixture")!).render(<Fixture />));
  check(drawn() && latest() === true, "收起条露着：监控按收起条采样");
  await hidesAndReturns("贴边隐藏", () => set({ tucked: true }), () => set({ tucked: false }));
  await hidesAndReturns("岛展开", () => set({ mode: "expanded" }), () => set({ mode: "collapsed" }));
  await hidesAndReturns("在屏幕侧边竖排", () => set({ side: "left" }), () => set({ side: null }));
  await hidesAndReturns("窗口隐藏", () => hidePage(true), () => hidePage(false));
  await hidesAndReturns("屏幕休眠", () => displays(false), () => displays(true));
  const nudges: [string, () => unknown][] = [
    ["鼠标在岛上动", () => window.dispatchEvent(new PointerEvent("pointermove"))],
    ["用户换了前台应用", () => emit("foreground-app-changed", {})],
  ];
  for (const [name, nudge] of nudges) {
    await displays(false);
    awakeNow = false;
    await turn(nudge);
    check(watching.length === 0, `屏幕真的休眠时，${name}不算醒来`);
    asked = 0;
    for (let move = 0; move < 10; move += 1) await turn(nudges[0][1]);
    check(asked <= 2, `鼠标一直在动时不反复查（0.6 秒多里查了 ${asked} 次）`);
    await turn(() => new Promise((resolve) => setTimeout(resolve, 500)));
    awakeNow = true;
    await turn(nudge);
    check(latest() === true, `漏了唤醒通知：${name}后重新查一次就恢复`);
  }
  await set({ tucked: true });
  check(drawn(), "贴边隐藏时组件还在，露出来不闪空");
  results.textContent = messages.join("\n");
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  results.dataset.result = "failed";
  console.error(error);
}
