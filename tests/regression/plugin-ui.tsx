import { act, useState } from "react";
import { createRoot } from "react-dom/client";
import "../../src/styles/tokens.css";
import "../../src/features/plugin-kernel/PluginSlot.css";
import "../../packages/plugin-base/src/client/ui.css";
import { Button, EmptyState, ListRow, Spinner, Switch, TextInput } from "../../packages/plugin-base/src/client/ui.mjs";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

const LONG = "一个很长很长的插件按钮名字，长到一行放不下也不能撑破卡片".repeat(2);
const submitted: string[] = [];

function Kit({ tone }: { tone: "dark" | "light" }) {
  const [on, setOn] = useState(false);
  const [text, setText] = useState("");
  return (
    <div className={tone === "light" ? "tone island-light" : "tone"} data-tone={tone}>
      <div className="plugin-slot">
        <div style={{ display: "flex", gap: 6, minWidth: 0 }}>
          <Button variant="primary">保存</Button>
          <Button>取消</Button>
          <Button variant="ghost" size="sm">更多</Button>
          <Button variant="danger" disabled>删除</Button>
        </div>
        <Button className="long-button">{LONG}</Button>
        <ListRow title="东京" subtitle="晴 18°，明天有雨" trailing="12:30" onClick={() => undefined} selected />
        <ListRow title={LONG} subtitle={LONG} />
        <Switch checked={on} onChange={setOn} label="每天早上提醒" />
        <TextInput label="城市" value={text} onChange={setText} onSubmit={(value) => submitted.push(`${tone}:${value}`)} placeholder="输入城市名" />
        <EmptyState title="还没有城市" description="加一个城市，岛上就会显示那里的天气。" action={<Button size="sm">添加城市</Button>} />
        <Spinner label="正在加载" />
      </div>
    </div>
  );
}

const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (ok: unknown, message: string) => {
  if (!ok) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const $ = <T extends Element = HTMLElement>(selector: string, root: ParentNode = document) => root.querySelector<T>(selector);
const $$ = <T extends Element = HTMLElement>(selector: string, root: ParentNode = document) => [...root.querySelectorAll<T>(selector)];
const tone = (name: string) => $(`[data-tone=${name}]`)!;
const color = (element: Element | null, property = "color") => (element ? getComputedStyle(element).getPropertyValue(property) : "");
const overflowing = (root: Element) => $$<HTMLElement>("*", root).filter((element) => element.getBoundingClientRect().right > root.getBoundingClientRect().right + 0.5);

async function run() {
  await act(async () => createRoot(stage).render(<><Kit tone="dark" /><Kit tone="light" /></>));
  for (const name of ["dark", "light"]) {
    const root = tone(name);
    check($$(".fuyu-ui-button", root).length === 6 && $(".fuyu-ui-row", root) && $("[role=switch]", root) && $(".fuyu-ui-input", root) && $(".fuyu-ui-empty", root) && $("[role=status].fuyu-ui-spinner", root), `${name}：六种组件都画出来了`);
    check(overflowing(root).length === 0, `${name}：长按钮名和长行字都收在卡片里`);
    const primary = $(".fuyu-ui-button--primary", root);
    check(color(primary) !== color(primary, "background-color"), `${name}：主按钮的字和底色分得开`);
    check($<HTMLButtonElement>(".fuyu-ui-button--danger", root)!.disabled && $(".fuyu-ui-row--action", root)?.tagName === "BUTTON" && $(".fuyu-ui-row:not(.fuyu-ui-row--action)", root)?.tagName === "DIV", `${name}：停用的按钮按不了，能点的行是按钮、只看的行不是`);
    check(getComputedStyle($(".fuyu-ui-spinner__ring", root)!).animationName === "fuyu-ui-spin", `${name}：加载中在转`);
  }
  check(color($(".fuyu-ui-row__title", tone("dark"))) !== color($(".fuyu-ui-row__title", tone("light"))), "深浅两套主题下文字颜色跟着变");
  check(color($(".fuyu-ui-input", tone("dark")), "background-color") !== color($(".fuyu-ui-input", tone("light")), "background-color"), "输入框底色跟着深浅变");

  const root = tone("dark");
  const toggle = $<HTMLButtonElement>("[role=switch]", root)!;
  toggle.focus();
  check(document.activeElement === toggle && toggle.tabIndex === 0, "开关能用 Tab 走到");
  await act(async () => toggle.click());
  check(toggle.getAttribute("aria-checked") === "true" && toggle.classList.contains("fuyu-ui-switch--on"), "按一下开关就打开，aria-checked 跟着变");
  const input = $<HTMLInputElement>(".fuyu-ui-input", root)!;
  const label = $<HTMLLabelElement>(".fuyu-ui-field__label", root)!;
  check(label.htmlFor === input.id && input.id !== "", "输入框的标题和输入框连着，读屏读得出");
  input.focus();
  await act(async () => {
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
    setter.call(input, "大阪");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await act(async () => input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
  check(input.value === "大阪" && submitted.join() === "dark:大阪", "输入后按回车交出当前的字");
  const tabbable = $$<HTMLElement>("button:not(:disabled), input:not(:disabled)", root);
  check(tabbable.every((element) => element.tabIndex === 0), "能用的按钮、行、开关和输入框都在 Tab 顺序里");

  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
}

run().catch((error: unknown) => {
  results.textContent = `${messages.join("\n")}\n\n✗ ${error instanceof Error ? error.message : String(error)}`;
  results.dataset.result = "failed";
});
