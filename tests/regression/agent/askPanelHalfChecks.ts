import type { AiMessage } from "@fuyu/plugin-services";

export const HALF = "说到一半";
export const HALF_ANSWER = "这是前半段";

type Panel = {
  check: (condition: unknown, label: string) => void;
  until: (condition: () => boolean, ms?: number) => Promise<boolean>;
  type: (value: string) => Promise<void>;
  key: (name: string) => Promise<boolean>;
  click: (element: HTMLElement | null | undefined) => Promise<void>;
  edit: (field: HTMLInputElement, value: string) => Promise<void>;
  all: (selector: string) => HTMLElement[];
  asked: AiMessage[][];
  signals: Array<AbortSignal | undefined>;
  pauseAnswers: () => () => void;
  setShown: (shown: boolean) => Promise<void>;
  settled: () => Promise<boolean>;
};

export async function checkHalfAnswers({ check, until, type, key, click, edit, all, asked, signals, pauseAnswers, setShown, settled }: Panel) {
  const lastAnswer = () => all(".ask-panel__answer").pop()?.textContent ?? "";
  const lastSignal = () => signals[signals.length - 1];
  const send = async (question: string) => {
    const before = asked.length;
    await type(question);
    await key("Enter");
    await until(() => asked.length === before + 1);
  };

  await send(HALF);
  check(await until(() => all(".ask-panel__failure").length === 1) && all(".ask-panel__failure")[0].textContent?.includes("没有答完") && lastAnswer() === HALF_ANSWER, "答到一半出错时说明原因，已经出来的内容还在");
  await send("接着说");
  await settled();
  check(all(".ask-panel__answer").some((answer) => answer.textContent === HALF_ANSWER), "接着问时半截回答还留在对话里");
  check(!asked[asked.length - 1].some((message) => message.text === HALF || message.text === HALF_ANSWER), "半截回答不发给模型");
  check(lastSignal()?.aborted === false, "答完的请求不会再被停一次");

  let resume = pauseAnswers();
  await send("还没答完就改");
  const replaced = lastSignal();
  check(replaced?.aborted === false, "正在回答的请求没有被停");
  await click(all(".ask-panel__question-edit").pop());
  await edit(all(".ask-panel__edit--turn .ask-panel__edit-input")[0] as HTMLInputElement, "改过的问题");
  await click(all(".ask-panel__edit--turn .ask-panel__edit-btn--primary")[0]);
  check(replaced?.aborted === true && lastSignal()?.aborted === false, "改问题重发时停掉旧的请求，只留新的");
  resume();
  await settled();

  resume = pauseAnswers();
  await send("还没答完就收起");
  const closed = lastSignal();
  await setShown(false);
  check(closed?.aborted === true, "收起快问时停掉还没答完的请求");
  resume();
  await setShown(true);
  await send("回来再问");
  await settled();
}
