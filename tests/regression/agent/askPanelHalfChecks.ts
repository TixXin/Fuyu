import type { AiMessage } from "@fuyu/plugin-services";

export const HALF = "说到一半";
export const HALF_ANSWER = "这是前半段";

type Panel = {
  check: (condition: unknown, label: string) => void;
  until: (condition: () => boolean, ms?: number) => Promise<boolean>;
  type: (value: string) => Promise<void>;
  key: (name: string) => Promise<boolean>;
  all: (selector: string) => HTMLElement[];
  asked: AiMessage[][];
  settled: () => Promise<boolean>;
};

export async function checkHalfAnswers({ check, until, type, key, all, asked, settled }: Panel) {
  const lastAnswer = () => all(".ask-panel__answer").pop()?.textContent ?? "";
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
}
