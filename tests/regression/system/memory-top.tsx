import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/features/system-widgets/systemWidgets.css";
import { SystemStatusWidget } from "../../../src/desktop/ui/features/system-widgets/SystemWidgets";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { cellsToPx } from "../../../src/desktop/ui/lib/settings/customPanels";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
const MB = 1024 * 1024;
mockIPC((command) => {
  if (command !== "get_top_memory_apps") return null;
  return {
    apps: [
      { key: "fuyu", name: "fuyu", memoryBytes: 1085 * MB, processCount: 11, protected: "selfApp", canTrim: false },
      { key: "chrome", name: "chrome", memoryBytes: 593 * MB, processCount: 16, protected: null, canTrim: true },
      { key: "chat", name: "ChatGPT", memoryBytes: 244 * MB, processCount: 12, protected: null, canTrim: true },
      { key: "code", name: "Code", memoryBytes: 200 * MB, processCount: 4, protected: null, canTrim: true },
      { key: "explorer", name: "explorer", memoryBytes: 120 * MB, processCount: 1, protected: "system", canTrim: false },
    ],
    trimSupported: true,
    reclaimableCount: 3,
  };
}, { shouldMockEvents: true });

const fixture = document.getElementById("fixture")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, label: string) => {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
};
const rows = () => [...fixture.querySelectorAll<HTMLElement>(".sys-mem-top__row")];
const rings = () => [...fixture.querySelectorAll<HTMLElement>(".sys-ring")];

function visible(element: HTMLElement) {
  const own = element.getBoundingClientRect();
  let { left, right, top, bottom } = own;
  for (let parent = element.parentElement; parent; parent = parent.parentElement) {
    if (getComputedStyle(parent).overflow !== "visible") {
      const box = parent.getBoundingClientRect();
      left = Math.max(left, box.left);
      right = Math.min(right, box.right);
      top = Math.max(top, box.top);
      bottom = Math.min(bottom, box.bottom);
    }
    if (parent === fixture) break;
  }
  return own.width * own.height > 0 ? (Math.max(0, right - left) * Math.max(0, bottom - top)) / (own.width * own.height) : 0;
}
const whole = (elements: HTMLElement[]) => elements.filter((element) => visible(element) > 0.97).length;
const partial = (elements: HTMLElement[]) => elements.filter((element) => visible(element) > 0.01 && visible(element) <= 0.97).length;

async function open(size: "s" | "m", width: number, height: number) {
  fixture.style.width = `${width}px`;
  fixture.style.height = `${height}px`;
  const root = createRoot(fixture);
  await act(async () => { root.render(<I18nProvider><SystemStatusWidget size={size} /></I18nProvider>); });
  if (size === "s") await act(async () => { fixture.querySelector<HTMLButtonElement>("[data-action='open-memory-top']")!.click(); });
  await until(() => rows().length === 5);
  return root;
}

async function settled() {
  await act(async () => {
    for (let at = 0; at < 3; at += 1) await new Promise((resolve) => requestAnimationFrame(resolve));
  });
}

try {
  const wide = await open("m", cellsToPx(2), cellsToPx(1));
  await settled();
  check(partial(rows()) === 0 && whole(rows()) >= 2, `两格宽一格高：列表只露出整行（整行 ${whole(rows())}，半行 ${partial(rows())}）`);
  check(partial(rings()) === 0 && whole(rings()) === 1, `两格宽一格高：圆环只放得下一个就只放一个（整个 ${whole(rings())}，半个 ${partial(rings())}）`);
  const list = fixture.querySelector<HTMLElement>(".sys-mem-top__list")!;
  await act(async () => { list.scrollTop = list.scrollHeight; });
  await settled();
  check(partial(rows()) === 0 && visible(rows()[4]) > 0.97, "列表滚到底能看到最后一个，也没有半行");
  const uneven: string[] = [];
  for (let height = cellsToPx(1); height <= cellsToPx(2); height += 7) {
    fixture.style.height = `${height}px`;
    await settled();
    if (partial(rows()) > 0 || partial(rings()) > 0) uneven.push(`${height}`);
  }
  check(uneven.length === 0, `卡片从一格拉到两格高，一路都没有半行、半个圆环${uneven.length > 0 ? `（${uneven.join("、")}）` : ""}`);
  check(whole(rows()) === 5 && whole(rings()) === 2, "两格高时五行、两个圆环都在");
  await act(async () => { wide.unmount(); });
  const small = await open("s", cellsToPx(1), cellsToPx(1));
  await settled();
  check(partial(rows()) === 0 && whole(rows()) >= 1, `一格的小卡片点开列表也没有半行（整行 ${whole(rows())}）`);
  await act(async () => { small.unmount(); });
  await open("m", cellsToPx(2), cellsToPx(1));
  await settled();
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
