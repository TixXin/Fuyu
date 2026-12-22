import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { setShellOpen, setShellPlugins } from "../../../src/desktop/ui/features/plugin-kernel/shellLink";

const PLUGIN = "@test/pad";
type Area = { x: number; y: number; width: number; height: number } | null;
const areas: Area[] = [];
let closed = 0;

Object.assign(globalThis, { isTauri: true });
mockIPC((command, args) => {
  if (command === "get_plugin_host_connection") return { enabled: false, port: null, token: null };
  if (command === "set_plugin_window_waiting") areas.push((args as { area: Area }).area);
  if (command === "close_plugin_window") closed += 1;
  return undefined;
}, { shouldMockEvents: true });

const { PluginWindowApp } = await import("../../../src/desktop/ui/windows/plugin-window/PluginWindowApp");
const results = document.getElementById("results")!;
const messages: string[] = [];
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const check = (ok: boolean, text: string) => {
  if (!ok) throw new Error(text);
  messages.push(`PASS ${text}`);
};
const until = async (test: () => boolean, text: string) => {
  for (let round = 0; round < 100 && !test(); round += 1) await wait(50);
  check(test(), text);
};
const last = () => areas[areas.length - 1] ?? null;
const bar = () => document.querySelector<HTMLElement>(".plugin-window-waiting");

function show(query: Record<string, string>) {
  history.replaceState(null, "", `?${new URLSearchParams({ plugin: PLUGIN, windowId: "main", title: "Pad", ...query })}`);
  const root = createRoot(document.getElementById("root")!);
  root.render(<I18nProvider><PluginWindowApp /></I18nProvider>);
  return () => root.unmount();
}

function cover(parent: Element, zIndex: number) {
  const layer = document.createElement("div");
  layer.style.cssText = `position: fixed; inset: 0; z-index: ${zIndex}`;
  parent.append(layer);
  return () => layer.remove();
}

const onTop = (target: Element) => {
  const point = target.getBoundingClientRect();
  return target.contains(document.elementFromPoint(point.x + point.width / 2, point.y + point.height / 2));
};

async function checkWindow(name: string, query: Record<string, string>) {
  areas.length = 0;
  setShellOpen(true);
  setShellPlugins([{ id: PLUGIN, state: "running" }]);
  const remove = show(query);
  await until(() => document.querySelector(".plugin-window-stage") !== null, `${name}：窗口画出来了`);
  await wait(1800);
  check(bar() === null, `${name}：插件在跑时没有等待提示`);
  setShellOpen(false);
  await wait(300);
  check(bar() === null, `${name}：短暂断开不闪提示`);
  await until(() => bar() !== null, `${name}：断开一会儿后显示在等`);
  setShellOpen(true);
  setShellPlugins([{ id: PLUGIN, state: "loading" }]);
  await wait(200);
  const shown = bar();
  check(shown !== null && Boolean(shown.textContent?.trim()), `${name}：宿主回来但插件还在启动时继续显示`);
  const box = shown!.getBoundingClientRect();
  check(box.left >= 0 && box.right <= innerWidth && box.bottom <= innerHeight && box.width > 40, `${name}：提示完整落在窗口里`);
  check(shown!.closest(".plugin-window-stage") === null, `${name}：提示不跟着窗口内容变透明`);
  await until(() => last() !== null, `${name}：把能点的区域报给了 Rust`);
  check(Math.abs(last()!.width - box.width) < 1, `${name}：报的区域就是提示条`);
  const before = closed;
  const button = shown!.querySelector("button")!;
  check(onTop(button), `${name}：关闭按钮没被挡住`);
  for (const [where, parent, zIndex] of [["平台对话框和通知", document.body, 10001], ["插件自己的浮层", document.querySelector(".plugin-slot")!, 2147483647]] as const) {
    const uncover = cover(parent, zIndex);
    check(onTop(button), `${name}：${where}盖不住关闭按钮`);
    uncover();
  }
  const reports = areas.length;
  document.dispatchEvent(new Event("visibilitychange"));
  check(areas.length === reports + 1 && last() !== null, `${name}：窗口重新露出来时再报一次能点的区域`);
  button.click();
  await until(() => closed === before + 1, `${name}：点关闭会关掉窗口`);
  setShellPlugins([{ id: PLUGIN, state: "running" }]);
  await until(() => bar() === null && areas.length > 0 && last() === null, `${name}：插件恢复后提示收起`);
  remove();
}

try {
  await checkWindow("带标题栏", { kind: "overlay" });
  await checkWindow("无边框半透明", { kind: "overlay", frameless: "1", opacity: "0.3" });
  await checkWindow("桌面小窗", { kind: "widget" });
  results.textContent = messages.join("\n");
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  results.dataset.result = "failed";
  console.error(error);
}
