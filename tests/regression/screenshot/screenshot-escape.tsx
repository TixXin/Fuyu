import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { ScreenshotOverlay } from "../../../src/desktop/ui/windows/screenshot/ScreenshotOverlay";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });

const WIDTH = window.innerWidth;
const HEIGHT = window.innerHeight;
const calls: string[] = [];
mockIPC((command) => {
  calls.push(command);
  switch (command) {
    case "screenshot_session": return { id: 1, mode: "region", width: WIDTH, height: HEIGHT, underPointer: true };
    case "screenshot_frame": return new Uint8Array(WIDTH * HEIGHT * 4).fill(255).buffer;
    case "screenshot_targets": return [];
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows("screenshot-0");

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <I18nProvider>
      <ScreenshotOverlay />
    </I18nProvider>
  </StrictMode>,
);

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const until = async (done: () => boolean, limit = 5000) => {
  for (const end = performance.now() + limit; performance.now() < end && !done();) await wait(20);
  return done();
};
const pointer = (type: string, x: number, y: number) =>
  act(async () => { document.querySelector(".screenshot-overlay")!.dispatchEvent(new PointerEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0, pointerId: 1, isPrimary: true })); });
const key = (init: KeyboardEventInit) => act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, ...init })); });
const escape = (repeat = false) => key({ key: "Escape", repeat });
const drag = async (from: [number, number], to: [number, number]) => {
  await pointer("pointerdown", ...from);
  await pointer("pointermove", ...to);
  await pointer("pointerup", ...to);
};
const cancels = () => calls.filter((command) => command === "screenshot_cancel").length;
const prompted = () => [...document.querySelectorAll(".screenshot-overlay__hint, .screenshot-overlay__notice")].some((node) => node.textContent?.startsWith("还有没保存的标注：再按 Esc 放弃"));
const tool = (label: string) => document.querySelector<HTMLButtonElement>(`.screenshot-overlay__toolbar button[aria-label="${label}"]`);

async function runChecks() {
  try {
    check(await until(() => calls.includes("screenshot_overlay_ready")), "The overlay is ready");
    await drag([40, 40], [300, 240]);
    check(await until(() => tool("矩形（R）") !== null), "A region is chosen");
    await escape();
    check(cancels() === 1 && !prompted(), "With nothing drawn one Esc quits at once");

    await act(async () => { tool("矩形（R）")!.click(); });
    await drag([80, 80], [160, 160]);
    await escape();
    check(cancels() === 1 && prompted(), "With a mark drawn and none selected, Esc asks instead of quitting");
    await wait(150);
    await escape(true);
    check(cancels() === 1, "Holding Esc down is not the second press");
    await escape();
    check(cancels() === 2, "Esc again while the prompt shows quits");

    check(await until(() => !prompted()), "The prompt goes away once its three seconds are over");
    await escape();
    check(cancels() === 2 && prompted(), "…and a later Esc asks again");
    check(await until(() => !prompted()), "…with a prompt that expires again");

    await pointer("pointerdown", 200, 80);
    await pointer("pointermove", 260, 140);
    await act(async () => { await emit("screenshot-escape-confirm", 1); });
    check(!document.querySelector(".screenshot-overlay__toolbar") && prompted(), "While a mark is being drawn the toolbar is hidden but the prompt still shows");
    await pointer("pointerup", 260, 140);
    check(await until(() => !prompted()), "The prompt from the native side expires too");

    await act(async () => { tool("矩形（R）")!.click(); });
    await drag([80, 120], [80, 120]);
    check(tool("删除这个标注（Delete）"), "A click on the mark selects it");
    await act(async () => { await emit("screenshot-escape-confirm", 1); });
    await wait(150);
    await escape();
    check(cancels() === 2, "While the prompt shows, Esc on a selected mark only clears the selection");
    await escape();
    check(cancels() === 3, "…and the next one quits");
    check(await until(() => !prompted()), "The page ends without a prompt");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
