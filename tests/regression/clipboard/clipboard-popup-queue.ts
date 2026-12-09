import { act } from "react";

type Check = (condition: unknown, label: string) => void;

export async function checkQueue(check: Check, calls: string[]) {
  const $ = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(`#frame-dark ${selector}`);
  const $$ = (selector: string) => [...document.querySelectorAll<HTMLElement>(`#frame-dark ${selector}`)];
  const keyOn = (target: Element | null, init: KeyboardEventInit) => act(async () => {
    target!.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
  });
  const search = () => $(".clipboard-popup__search input");
  const panelInput = () => $<HTMLInputElement>(".clipboard-panel__head input");
  const setValue = (target: HTMLInputElement | null, value: string) => act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(target, value);
    target!.dispatchEvent(new Event("input", { bubbles: true }));
  });
  const click = (target: HTMLElement | undefined | null) => act(async () => { target!.click(); });
  const status = () => $(".clipboard-split__status")?.textContent;
  const parts = () => $$(".clipboard-split__parts li").map((part) => part.textContent);
  const queued = () => $$(".clipboard-queue__row .clipboard-queue__text").map((row) => row.textContent);
  const button = (label: string) => $$(".clipboard-queue button").find((entry) => entry.textContent?.includes(label));

  await keyOn(search(), { key: "Home" });
  await keyOn(search(), { key: "k", ctrlKey: true });
  await setValue(panelInput(), "拆分");
  await keyOn(panelInput(), { key: "Enter" });
  check($(".clipboard-split") && status() === "拆成 1 段", "动作面板「拆分进队列」打开拆分页，默认按行，先看会拆成几段");
  await keyOn(panelInput(), { key: "Tab" });
  check(status() === "拆成 2 段" && parts().join("|") === "主题从此不包含尺寸和显示内容|可以吗", "Tab 换成按逗号，预览列出每一段");
  await setValue(panelInput(), "不包含");
  check($('.clipboard-split__mode[aria-pressed="true"]')?.textContent === "分隔符" && parts().join("|") === "主题从此|尺寸和显示内容，可以吗", "直接打字就按输入的分隔符拆");
  await click($$(".clipboard-split__mode").find((mode) => mode.textContent === "正则"));
  await setValue(panelInput(), "[");
  check(status() === "正则写错了，或者能匹配空字符" && $<HTMLButtonElement>(".clipboard-split__add")?.disabled, "正则写错时说明原因，不能加进队列");
  await setValue(panelInput(), "，|从此");
  check(parts().join("|") === "主题|不包含尺寸和显示内容|可以吗", "正则拆分");
  await keyOn(panelInput(), { key: "Enter" });
  check(!$(".clipboard-panel") && queued().join("|") === "主题|不包含尺寸和显示内容|可以吗" && $$(".clipboard-queue__piece").length === 3, "Enter 把三段排进粘贴队列，标着「拆出」");

  await act(async () => {
    $$(".clipboard-popup__row")[1].dispatchEvent(new MouseEvent("click", { bubbles: true, ctrlKey: true }));
  });
  check(queued().length === 4 && $(".clipboard-queue__head strong")?.textContent === "粘贴队列 · 4 条", "拆出的片段和挑的条目排在同一个队列里");
  await keyOn(search(), { key: "Enter" });
  check(calls.includes("sequence:text=主题,text=不包含尺寸和显示内容,text=可以吗,t2"), "逐条粘贴按队列顺序送出片段和条目");
  await click(button("全部粘贴"));
  check(calls.some((call) => call.startsWith("ipc:paste_clipboard_text:") && call.includes(JSON.stringify("主题\n不包含尺寸和显示内容\n可以吗"))), "全部粘贴按顺序用换行合成一次粘贴");
  await click(button("撤销"));
  check(queued().length === 3, "撤销退回上一步：去掉刚挑的条目");
  await click(button("撤销"));
  check(!$(".clipboard-queue") && $(".clipboard-popup__hint"), "再撤销一次，拆分也退回，底栏回来");
}
