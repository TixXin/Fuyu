import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { ScreenshotOverlay } from "../../../src/desktop/ui/windows/screenshot/ScreenshotOverlay";
import { drag, key } from "./screenshotOverlayInput";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });

const WIDTH = window.innerWidth;
const HEIGHT = window.innerHeight;
let answer: { resolve: (value: unknown) => void; reject: (error: unknown) => void } | null = null;
const calls: { command: string; headers: Record<string, string> }[] = [];
mockIPC((command) => {
  switch (command) {
    case "screenshot_session": return { id: 1, mode: "region", width: WIDTH, height: HEIGHT, underPointer: true };
    case "screenshot_frame": return new Uint8Array(WIDTH * HEIGHT * 4).map((_, index) => (index % 4 === 3 ? 255 : 128)).buffer;
    case "screenshot_targets": return [];
    case "screenshot_finish": return new Promise((resolve, reject) => { answer = { resolve, reject }; });
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows("screenshot-0");
type Internals = { invoke: (command: string, payload: unknown, options?: { headers?: Record<string, string> }) => Promise<unknown> };
const internals = (window as unknown as { __TAURI_INTERNALS__: Internals }).__TAURI_INTERNALS__;
const mockedInvoke = internals.invoke;
internals.invoke = (command, payload, options) => {
  calls.push({ command, headers: options?.headers ?? {} });
  return mockedInvoke(command, payload, options);
};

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
const finishes = () => calls.filter((call) => call.command === "screenshot_finish").map((call) => call.headers["x-action"]);
const notice = () => document.querySelector(".screenshot-overlay__toolbar")?.textContent ?? "";
const settle = (how: () => void) => act(async () => { how(); await new Promise((resolve) => setTimeout(resolve, 20)); });
const session = async (id: number) => {
  const ready = calls.filter((call) => call.command === "screenshot_overlay_ready").length;
  await act(async () => { await emit("screenshot-ended"); });
  await act(async () => { await emit("screenshot-session", { id, mode: "region", width: WIDTH, height: HEIGHT, underPointer: true }); });
  for (let tries = 0; tries < 50 && calls.filter((call) => call.command === "screenshot_overlay_ready").length === ready; tries += 1) await wait(20);
  await drag([60, 60], [260, 220]);
};

async function runChecks() {
  try {
    for (let tries = 0; tries < 50 && !calls.some((call) => call.command === "screenshot_overlay_ready"); tries += 1) await wait(20);
    await drag([40, 40], [240, 200]);
    for (let press = 0; press < 3; press += 1) await key({ key: "s", ctrlKey: true, repeat: press > 0 });
    check(finishes().join() === "save", `Holding Ctrl+S saves one file, not one per repeat (${finishes().join()})`);
    await settle(() => answer!.reject("disk full"));
    check(notice().includes("disk full") || document.body.textContent?.includes("disk full"), "A save that fails says why");
    await key({ key: "s", ctrlKey: true });
    check(finishes().join() === "save,save", "…and can be tried again");

    await session(2);
    await key({ key: "Enter" });
    check(finishes().join() === "save,save,copy", "A slow save from the last screenshot does not hold up the next one");
    await settle(() => answer!.resolve(null));

    await session(3);
    await key({ key: "t" });
    await settle(() => answer!.resolve(null));
    await key({ key: "t", repeat: true });
    check(finishes().join() === "save,save,copy,pin", `Holding T pins once, also while the pin is taking over (${finishes().join()})`);

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
