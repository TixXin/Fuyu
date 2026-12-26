import { act } from "react";
import type { OcrWord } from "../../../src/desktop/ui/features/screenshot/redact";
import { key } from "./screenshotOverlayInput";

type Page = {
  calls: readonly { command: string; payload: unknown }[];
  check: (condition: unknown, message: string) => void;
  wait: (ms: number) => Promise<void>;
  inPlaceButton: () => HTMLButtonElement | null;
  show: (words: OcrWord[][] | null, answer: (text: string) => string) => void;
};

export async function checkTranslationFailures({ calls, check, wait, inPlaceButton, show }: Page) {
  const slowDown = (detail: string) => { throw { code: "translation.rateLimited", message: "x", args: { service: "DeepSeek" }, detail }; };
  const settled = async () => { for (let tries = 0; tries < 50 && (tries === 0 || inPlaceButton()?.disabled); tries += 1) await wait(20); };
  const toolbar = () => document.querySelector<HTMLElement>(".screenshot-overlay__toolbar")!;
  const widthBefore = toolbar().offsetWidth;
  show(null, () => slowDown("requests per minute exceeded ".repeat(7).slice(0, 200)));
  await act(async () => { inPlaceButton()!.click(); });
  await settled();
  const said = toolbar().querySelector<HTMLElement>(".screenshot-overlay__notice")!;
  const copyAt = toolbar().querySelector<HTMLElement>('button[aria-label="复制（Enter）"]')!.getBoundingClientRect();
  const barAt = toolbar().getBoundingClientRect();
  check(said.title.includes("requests per minute") && toolbar().offsetWidth === widthBefore && said.offsetHeight > 20 && said.offsetHeight <= 58, `A 200-letter reason wraps within the toolbar's own width (${toolbar().offsetWidth} px of ${window.innerWidth}, ${said.offsetHeight} px high)`);
  check(copyAt.left >= 0 && copyAt.right <= window.innerWidth && barAt.top >= 0 && barAt.bottom <= window.innerHeight, "…so Copy and the whole toolbar stay on the screen");
  show([[{ text: "Hello", x: 60, y: 80, width: 60, height: 20 }], [{ text: "again", x: 60, y: 160, width: 60, height: 20 }]], (text) => (text === "Hello" ? "你好" : text === "again" ? slowDown("slow down") : "one line"));
  await act(async () => { inPlaceButton()!.click(); });
  await settled();
  check(inPlaceButton()?.getAttribute("aria-label") === "再译没译出来的几段" && toolbar().textContent?.includes("有 1 段没译出来"), "When a part fails the button offers to translate only that part");
  const askedBefore = calls.filter((call) => call.command === "translate_text").length;
  show(null, () => "再次");
  await act(async () => { inPlaceButton()!.click(); });
  await settled();
  const asked = calls.filter((call) => call.command === "translate_text").slice(askedBefore);
  check(asked.length === 1 && JSON.stringify(asked[0].payload).includes('"text":"again"') && inPlaceButton()?.getAttribute("aria-label") === "显示原图对照" && !toolbar().querySelector(".screenshot-overlay__notice"), "…and asks for that part alone, after which everything is translated");
  await key({ key: "z", ctrlKey: true });
  check(inPlaceButton()?.getAttribute("aria-label") === "再译没译出来的几段", "Undoing the second part offers it again");
  await key({ key: "z", ctrlKey: true });
  check(inPlaceButton()?.getAttribute("aria-label") === "原位翻译（只发识别出的文字）", "Undoing the first part starts over");
}
