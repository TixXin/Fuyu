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
const sent: { command: string; payload: unknown }[] = [];
let otherOverlayUnsaved: boolean | Promise<boolean> = false;
Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async () => undefined } });
mockIPC((command, payload) => {
  calls.push(command);
  sent.push({ command, payload });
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
const lastPayload = (command: string) => JSON.stringify(sent.filter((call) => call.command === command).slice(-1)[0]?.payload);
const hints = () => [...document.querySelectorAll(".screenshot-overlay__hint")].map((node) => node.textContent ?? "");
const newSession = async (id: number) => {
  const before = calls.filter((command) => command === "screenshot_overlay_ready").length;
  await act(async () => { await emit("screenshot-ended"); });
  await act(async () => { await emit("screenshot-session", { id, mode: "region", width: WIDTH, height: HEIGHT, underPointer: true }); });
  await until(() => calls.filter((command) => command === "screenshot_overlay_ready").length > before);
};
const escapeWhileAsking = async (answer: boolean, meanwhile: () => Promise<void>) => {
  let reply = (_: boolean) => {};
  otherOverlayUnsaved = new Promise<boolean>((resolve) => { reply = resolve; });
  await escape();
  await meanwhile();
  await act(async () => { reply(answer); });
  await wait(50);
  otherOverlayUnsaved = false;
};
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

    await newSession(2);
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
    check(lastPayload("screenshot_overlay_unsaved") === JSON.stringify({ session: 2, unsaved: true }), "The marks are reported as unsaved until then");
    await act(async () => { await emit("screenshot-long", "screenshot-0"); });
    check(!prompted(), "A long screenshot takes the prompt off the screen it captures");
    await act(async () => { await emit("screenshot-escape-confirm", 2); });
    check(!prompted(), "…and does not show it while it runs");
    check(lastPayload("screenshot_overlay_unsaved") === JSON.stringify({ session: 2, unsaved: false }), "…and the marks no longer count as unsaved");

    await newSession(3);
    check(hints().length === 1 && !prompted(), "A screen without a region shows how to select one");
    otherOverlayUnsaved = true;
    await escape();
    check(hints().length === 1 && prompted(), "The quit prompt takes the place of the selection hint");
    check(await until(() => !prompted()) && hints().length === 1, "…which comes back once the prompt expires");
    await pointer("pointermove", 120, 120);
    await key({ key: "c" });
    check(await until(() => hints().some((text) => text.includes("#"))) && hints().length === 1, `Copying a colour shows only its notice (${hints().join(" | ")})`);
    await escape();
    check(hints().length === 1 && prompted(), "The quit prompt takes the place of the colour notice too");
    await until(() => !prompted());
    otherOverlayUnsaved = false;

    const kept = cancels();
    await escapeWhileAsking(false, () => newSession(4));
    check(cancels() === kept, "An Esc answered after its screenshot was replaced does not close the new one");
    await escapeWhileAsking(true, () => newSession(5));
    check(cancels() === kept && !prompted(), "…and does not prompt over the new one");
    await escapeWhileAsking(false, () => act(async () => { await emit("screenshot-long", "screenshot-0"); }));
    check(cancels() === kept, "An Esc answered after a long screenshot started does not end it");
    await newSession(6);
    await escape();
    check(cancels() === kept + 1 && lastPayload("screenshot_cancel") === JSON.stringify({ session: 6 }), "Quitting names the screenshot it closes");

    await act(async () => { await emit("screenshot-ended"); });
    await escape();
    check(cancels() === kept + 1, "Once the screenshot is over, Esc cancels nothing");
    await act(async () => { document.querySelector(".screenshot-overlay")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); });
    check(cancels() === kept + 1, "…and neither does a right click");

    await newSession(7);
    await drag([40, 40], [300, 240]);
    await until(() => tool("矩形（R）") !== null);
    await act(async () => { tool("矩形（R）")!.click(); });
    await escapeWhileAsking(false, () => drag([80, 80], [160, 160]));
    check(cancels() === kept + 1 && prompted(), "A mark drawn while an Esc waits for its answer is not lost");
    await act(async () => { await emit("screenshot-ended"); });

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
