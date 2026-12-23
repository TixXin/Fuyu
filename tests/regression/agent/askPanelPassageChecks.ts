import type { AiMessage } from "@fuyu/plugin-services";

type Panel = {
  check: (condition: unknown, label: string) => void;
  until: (condition: () => boolean, ms?: number) => Promise<boolean>;
  type: (value: string) => Promise<void>;
  key: (name: string) => Promise<boolean>;
  click: (element: HTMLElement | null | undefined) => Promise<void>;
  input: () => HTMLInputElement;
  all: (selector: string) => HTMLElement[];
  asked: AiMessage[][];
  open: (text: string) => Promise<void>;
};

export async function checkLongPassage({ check, until, type, key, click, input, all, asked, open }: Panel) {
  const last = () => {
    const messages = asked[asked.length - 1] ?? [];
    return messages[messages.length - 1]?.text ?? "";
  };
  const idle = () => until(() => all(".ask-panel__thinking").length === 0 && input().placeholder === "接着问，回车发送");
  const passage = () => all(".ask-panel__passage")[0];
  const before = asked.length;

  await open("短选文");
  check(input().value === "短选文" && !passage(), "放得下的选文还是直接放进输入条");

  await open("长".repeat(15_000));
  check(input().value === "" && passage()?.textContent?.includes("12000"), "太长的选文单独放一行，写明只带前多少字，输入条空着等问题");
  await type("总结一下");
  check(passage()?.textContent?.includes("11994"), "补了问题后，能带的字数跟着变");
  await key("Enter");
  check(await until(() => asked.length === before + 1) && last().startsWith("总结一下\n\n长") && last().length === 12_000, "问题在前、选文在后一起发出去，不超过上限");
  check(input().value === "" && !passage(), "发出去后选文不再带着");
  await idle();

  await open("");
  await open("长".repeat(13_000));
  await click(all("button[aria-label='不带这段选文']")[0]);
  check(!passage() && all(".ask-panel__icon--send").length === 0, "可以把选文去掉");
  await open("");
}
