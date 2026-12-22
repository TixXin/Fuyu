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
let otherOverlayUnsaved = false;
mockIPC((command) => {
  calls.push(command);
  switch (command) {
    case "screenshot_session": return { id: 1, mode: "region", width: WIDTH, height: HEIGHT, underPointer: true };
    case "screenshot_frame": return new Uint8Array(WIDTH * HEIGHT * 4).fill(255).buffer;
    case "screenshot_targets": return [];
    case "screenshot_any_unsaved": return otherOverlayUnsaved;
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
const escapeFromAnotherClock = (offset: number) => act(async () => {
  const event = new KeyboardEvent("keydown", { bubbles: true, key: "Escape" });
  Object.defineProperty(event, "timeStamp", { value: performance.now() + offset });
  window.dispatchEvent(event);
});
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
    check(await until(() => !prompted()), "The prompt expires once more");

    for (const offset of [-3_600_000, 3_600_000]) {
      const before = cancels();
      await escapeFromAnotherClock(offset);
      await wait(150);
      await escapeFromAnotherClock(offset);
      check(cancels() === before + 1, `Two presses quit when the key events' clock is ${offset > 0 ? "ahead of" : "behind"} the page's`);
      await until(() => !prompted());
    }

    for (let undo = 0; undo < 4; undo += 1) await key({ key: "z", ctrlKey: true });
    const clean = cancels();
    await escape();
    check(cancels() === clean + 1 && !prompted(), "With the marks undone one Esc quits again");
    otherOverlayUnsaved = true;
    await escape();
    check(cancels() === clean + 1 && prompted(), "With unsaved marks on another screen, Esc on this clean one asks");
    await wait(150);
    await escape();
    check(cancels() === clean + 2, "…and a second press quits");
    otherOverlayUnsaved = false;
    await until(() => !prompted());

    await act(async () => { await emit("screenshot-ended"); });
    await act(async () => { await emit("screenshot-session", { id: 2, mode: "region", width: WIDTH, height: HEIGHT, underPointer: true }); });
    await until(() => calls.filter((command) => command === "screenshot_overlay_ready").length > 1);
    const bar = () => document.querySelector(".screenshot-overlay__toolbar")?.getBoundingClientRect();
    await drag([20, 90], [WIDTH - 20, HEIGHT - 4]);
    await until(() => tool("矩形（R）") !== null);
    await act(async () => { tool("矩形（R）")!.click(); });
    await drag([80, 150], [160, 200]);
    await escape();
    const hint = [...document.querySelectorAll<HTMLElement>(".screenshot-overlay__hint")].find((node) => node.textContent?.startsWith("还有没保存的标注"))!;
    hint.style.pointerEvents = "auto";
    const place = hint.getBoundingClientRect();
    const [left, top, right, bottom] = [Math.max(place.left, bar()!.left), Math.max(place.top, bar()!.top), Math.min(place.right, bar()!.right), Math.min(place.bottom, bar()!.bottom)];
    check(right > left && bottom > top, `The toolbar sits where the prompt is (${[left, top, right, bottom].map(Math.round).join(", ")})`);
    check(document.elementFromPoint((left + right) / 2, (top + bottom) / 2) === hint, "…and the prompt shows on top of it");
    await until(() => !prompted());

    await escape();
    check(prompted(), "The prompt shows before a long screenshot starts");
    await act(async () => { await emit("screenshot-long", "screenshot-0"); });
    check(!prompted(), "A long screenshot takes the prompt off the screen it captures");
    await act(async () => { await emit("screenshot-escape-confirm", 2); });
    check(!prompted(), "…and does not show it while it runs");
    await act(async () => { await emit("screenshot-ended"); });

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
