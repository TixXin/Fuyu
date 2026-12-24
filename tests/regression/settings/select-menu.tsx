import { act } from "react";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import { SettingsSelect } from "../../../src/desktop/ui/components/settings/SettingsSelect";
import { animationsFinished } from "../shared/pollUntil";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
const content = document.getElementById("content")!;
const panel = document.getElementById("panel")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, label: string) => {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
};
const OPTIONS = [{ value: "line", label: "一行提示" }, { value: "banner", label: "横幅" }, { value: "panel", label: "面板" }];
const PLACES = {
  left: { left: 16, top: 40 },
  right: { right: 16, top: 40 },
  bottom: { right: 16, bottom: 12 },
  corner: { left: 16, bottom: 12 },
} as const;

const root = createRoot(content);
const menu = () => content.querySelector<HTMLElement>("[role='listbox']")!;

async function open(place: keyof typeof PLACES) {
  await act(async () => { root.render(null); });
  await act(async () => {
    root.render(<div key={place} style={PLACES[place]}><SettingsSelect value="banner" options={OPTIONS} ariaLabel="消息提示方式" onChange={() => {}} /></div>);
  });
  await act(async () => { content.querySelector<HTMLButtonElement>("[role='combobox']")!.click(); });
  await animationsFinished(content);
  const box = menu().getBoundingClientRect();
  const area = panel.getBoundingClientRect();
  const trigger = content.querySelector("[role='combobox']")!.getBoundingClientRect();
  const inside = box.left >= area.left && box.right <= area.right && box.top >= area.top && box.bottom <= area.bottom;
  return { box, trigger, inside, where: `菜单 ${Math.round(box.left - area.left)}–${Math.round(box.right - area.left)}，区域宽 ${Math.round(area.width)}` };
}

try {
  const right = await open("right");
  check(right.inside && Math.abs(right.box.right - right.trigger.right) < 1 && right.box.top > right.trigger.bottom, "放得下时照旧：菜单在按钮下面、右边对齐");
  check(!menu().getAttribute("style"), "放得下时不加任何位移");
  const left = await open("left");
  check(left.inside && left.box.top > left.trigger.bottom, `按钮贴着左侧栏时，菜单整个露在内容区里（${left.where}）`);
  const option = menu().querySelector<HTMLElement>("[data-value='line']")!.getBoundingClientRect();
  check(document.elementFromPoint(option.left + 4, option.top + option.height / 2)?.closest("[role='listbox']") === menu(), "选项最左边点得到");
  const bottom = await open("bottom");
  check(bottom.inside && bottom.box.bottom < bottom.trigger.top, "按钮在最下面时，菜单往上开");
  const corner = await open("corner");
  check(corner.inside && corner.box.bottom < corner.trigger.top, "左下角两边都放不下时，往右挪也往上开");
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
  results.dataset.result = "failed";
}
