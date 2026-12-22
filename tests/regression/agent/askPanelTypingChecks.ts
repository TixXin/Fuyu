import type { AiMessage } from "@fuyu/plugin-services";

type Panel = {
  check: (condition: unknown, label: string) => void;
  until: (condition: () => boolean, ms?: number) => Promise<boolean>;
  type: (value: string) => Promise<void>;
  key: (name: string) => Promise<boolean>;
  imeKey: (name: string) => Promise<boolean>;
  edit: (field: HTMLInputElement, value: string) => Promise<void>;
  click: (element: HTMLElement | null | undefined) => Promise<void>;
  voiceState: (state: Record<string, unknown>) => Promise<unknown>;
  input: () => HTMLInputElement;
  status: () => string;
  all: (selector: string) => HTMLElement[];
  asked: AiMessage[][];
  pauseAnswers: () => () => void;
};

export async function checkTyping({ check, until, type, key, imeKey, edit, click, voiceState, input, status, all, asked, pauseAnswers }: Panel) {
  const questionOf = (messages: AiMessage[] | undefined) => messages?.[messages.length - 1]?.text ?? "";
  const last = () => questionOf(asked[asked.length - 1]);
  const idle = () => until(() => all(".ask-panel__thinking").length === 0 && input().placeholder === "接着问，回车发送");
  const before = asked.length;

  await type("nihao");
  await imeKey("Enter");
  check(asked.length === before && input().value === "nihao", "用输入法按回车上屏时不发送");
  await imeKey("Escape");
  check(input().value === "nihao", "用 Esc 取消选词时不清空输入条");

  await type("长".repeat(12_001));
  await key("Enter");
  check(asked.length === before && input().value.length === 12_001 && status() === "最多 12000 字，删短一点再发", "太长的问题不发送，写明上限，字还在");

  let resume = pauseAnswers();
  await type(`${"选中的文字".repeat(1000)} 这段什么意思`);
  await key("Enter");
  check(await until(() => asked.length === before + 1) && last().length > 5000 && last().endsWith("这段什么意思"), "长选文后面补的问题一起发出去");
  await type("排队的旧问题");
  await key("Enter");
  await click(all("button[aria-label='编辑排队追问']")[0]);
  await edit(all(".ask-panel__queue .ask-panel__edit-input")[0] as HTMLInputElement, "改好的问题");
  resume();
  await idle();
  check(asked.length === before + 1 && (all(".ask-panel__queue .ask-panel__edit-input")[0] as HTMLInputElement | undefined)?.value === "改好的问题", "正在改的排队追问不会被提前发走");
  await click(all(".ask-panel__queue .ask-panel__edit-btn--primary")[0]);
  check(await until(() => asked.length === before + 2) && last() === "改好的问题", "改完保存就接着发，发的是改好的");
  await idle();

  resume = pauseAnswers();
  await type("占住这一轮");
  await key("Enter");
  await type("第一条旧的");
  await key("Enter");
  await type("第二条");
  await key("Enter");
  await click(all("button[aria-label='编辑排队追问']")[0]);
  await edit(all(".ask-panel__queue .ask-panel__edit-input")[0] as HTMLInputElement, "第一条改过");
  resume();
  await idle();
  await click(all("button[aria-label='编辑排队追问']")[0]);
  check(await until(() => asked.length === before + 4) && last() === "第一条改过", "没保存就去改另一条时，先存好这一条再发");
  await click(all(".ask-panel__queue .ask-panel__edit-btn--primary")[0]);
  check(await until(() => asked.length === before + 5) && last() === "第二条", "另一条改完接着发");
  await idle();

  await type("帮我翻译成英文：");
  await voiceState({ phase: "recording", startedAtMs: 1, limitSeconds: 120, purpose: "ask" });
  await voiceState({ phase: "result", text: " 明天天气 ", purpose: "ask" });
  check(await until(() => asked.slice(before + 5).some((messages) => questionOf(messages) === "帮我翻译成英文：明天天气")) && input().value === "", "先打的字和说的话合成一个问题");
  await idle();
}
