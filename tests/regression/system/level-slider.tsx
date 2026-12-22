import { useState, type Dispatch, type SetStateAction } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/features/system-levels/plugin/levelsWidget.css";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { LevelsWidget } from "../../../src/desktop/ui/features/system-levels/plugin/levelsWidget";
import { LevelSlider } from "../../../src/desktop/ui/features/system-levels/plugin/levelSlider";

const POINTER_ID = 1;
const host = document.getElementById("widget")!;
const report = document.createElement("div");
const results = document.getElementById("results")!;
const messages: string[] = [];
const sent: number[] = [];
const dragging: boolean[] = [];
const volumeCalls: { level: number; from?: number }[] = [];

function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}

const nextFrame = () => new Promise((resolve) => requestAnimationFrame(resolve));

async function until(ready: () => unknown) {
  const deadline = performance.now() + 2000;
  while (!ready() && performance.now() < deadline) await nextFrame();
  return Boolean(ready());
}

mockIPC((command, args) => {
  if (command === "get_system_levels") return { volume: 0.5, muted: false, brightness: 0.5, brightnessSettable: true };
  if (command === "get_audio_outputs") return [];
  if (command === "set_system_volume") volumeCalls.push(args as { level: number; from?: number });
  return null;
}, { shouldMockEvents: true });

let setSettable: Dispatch<SetStateAction<boolean>>;

function Volume() {
  const [level, setLevel] = useState(0.2);
  const [settable, change] = useState(true);
  setSettable = change;
  return (
    <LevelSlider
      level={level}
      label="音量"
      title="音量"
      settable={settable}
      sendEveryMs={60_000}
      onLevel={setLevel}
      onSend={(next) => sent.push(Math.round(next * 100))}
      onDragging={(next) => dragging.push(next)}
    >
      {null}
    </LevelSlider>
  );
}

async function runReportChecks() {
  const volume = await until(() => report.querySelector<HTMLElement>("[role='slider'][tabindex='0']"));
  check(volume, "音量组件读到了系统音量");
  const slider = report.querySelector<HTMLElement>("[role='slider']")!;
  let captured = false;
  slider.setPointerCapture = () => {
    captured = true;
  };
  slider.hasPointerCapture = () => captured;
  const box = slider.getBoundingClientRect();
  const shown = () => Number(slider.getAttribute("aria-valuenow"));
  const dispatch = (type: string, level: number) =>
    slider.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: POINTER_ID, clientY: box.top + box.height * (1 - level) }));
  const systemReports = (level: number) => emit("system-level-changed", { kind: "volume", level, muted: false });

  await systemReports(0.25);
  check(await until(() => shown() === 25), `没在拖动时跟着系统音量走（实际 ${shown()}%）`);
  dispatch("pointerdown", 0.6);
  check(await until(() => shown() === 60), `按下后显示 60%（实际 ${shown()}%）`);
  await new Promise((resolve) => setTimeout(resolve, 400));
  await systemReports(0.25);
  await nextFrame();
  await nextFrame();
  check(shown() === 60, `按住不动时系统回报的旧音量不会把滑块拉回去（实际 ${shown()}%）`);
  dispatch("pointerup", 0.6);
  await systemReports(0.25);
  await nextFrame();
  await nextFrame();
  check(shown() === 60, `刚松手时迟到的回报也不算（实际 ${shown()}%）`);
  await new Promise((resolve) => setTimeout(resolve, 400));
  await systemReports(0.35);
  check(await until(() => shown() === 35), `松手一会儿后又跟着系统音量走（实际 ${shown()}%）`);

  const muted = () => slider.dataset.muted === "true";
  await emit("system-level-changed", { kind: "volume", level: 0.35, muted: true });
  check(await until(muted), "系统静音时显示静音");
  dispatch("pointerdown", 0.7);
  await emit("system-level-changed", { kind: "volume", level: 0.7, muted: true });
  dispatch("pointerup", 0.7);
  await nextFrame();
  await nextFrame();
  check(shown() === 70 && muted(), `静音时调音量，仍显示静音（实际 ${shown()}%，静音 ${muted()}）`);

  await new Promise((resolve) => setTimeout(resolve, 400));
  await emit("system-level-changed", { kind: "volume", level: 0.5, muted: true });
  check(await until(() => shown() === 50), "静音时停在 50%");
  volumeCalls.length = 0;
  dispatch("pointerdown", 0.25);
  await until(() => shown() === 25);
  dispatch("pointermove", 0.3);
  await until(() => shown() === 30);
  dispatch("pointerup", 0.3);
  check(volumeCalls.length >= 2 && volumeCalls.every((call) => call.from === 0.5), `一次拖动里每次都带着按下前的音量 50%（实际 ${JSON.stringify(volumeCalls)}）`);
  await until(() => shown() === 30);
  volumeCalls.length = 0;
  slider.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, key: "ArrowUp" }));
  check(volumeCalls.length === 1 && volumeCalls[0].from === undefined, `按方向键不算拖动（实际 ${JSON.stringify(volumeCalls)}）`);

  const brightness = report.querySelectorAll<HTMLElement>("[role='slider']")[1];
  let brightnessCaptured = false;
  brightness.setPointerCapture = () => {
    brightnessCaptured = true;
  };
  brightness.hasPointerCapture = () => brightnessCaptured;
  const brightnessBox = brightness.getBoundingClientRect();
  const brightnessShown = () => Number(brightness.getAttribute("aria-valuenow"));
  const press = (type: string, level: number) =>
    brightness.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: POINTER_ID, clientY: brightnessBox.top + brightnessBox.height * (1 - level) }));
  press("pointerdown", 0.8);
  check(await until(() => brightnessShown() === 80), `按下亮度后显示 80%（实际 ${brightnessShown()}%）`);
  await new Promise((resolve) => setTimeout(resolve, 900));
  await emit("system-level-changed", { kind: "brightness", level: 0.5 });
  await nextFrame();
  await nextFrame();
  check(brightnessShown() === 80, `按住亮度不动时，系统回报的旧亮度不会把滑块拉回去（实际 ${brightnessShown()}%）`);
  press("pointerup", 0.8);
}

async function runChecks() {
  const slider = host.querySelector<HTMLElement>("[role='slider']")!;
  let captured = false;
  slider.setPointerCapture = () => {
    captured = true;
  };
  slider.hasPointerCapture = () => captured;
  const box = slider.getBoundingClientRect();
  const at = (level: number) => box.top + box.height * (1 - level);
  const dispatch = (type: string, clientY = 0) =>
    slider.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: POINTER_ID, clientY }));
  const pointer = async (type: string, clientY = 0) => {
    dispatch(type, clientY);
    await nextFrame();
    await nextFrame();
  };
  const shown = () => Number(slider.getAttribute("aria-valuenow"));

  await pointer("pointerdown", at(0.5));
  await pointer("pointermove", at(0.3));
  check(shown() === 30, `拖到三成时显示 30%（实际 ${shown()}%）`);
  await pointer("pointercancel");
  check(shown() === 30, `拖动被系统打断后停在 30%（实际 ${shown()}%）`);
  check(sent[sent.length - 1] === 30, `打断后最后发出的音量是 30%（实际 ${sent.join(" → ")}）`);
  check(dragging[dragging.length - 1] === false, "打断后不再算拖动中");

  captured = false;
  await pointer("pointerdown", at(0.8));
  dispatch("pointermove", at(0.4));
  dispatch("pointercancel");
  check(sent[sent.length - 1] === 40, `刚拖动、界面还没重画就被打断，最后发出的仍是 40%（实际 ${sent.join(" → ")}）`);
  await nextFrame();
  await nextFrame();
  check(shown() === 40, `打断后显示也停在 40%（实际 ${shown()}%）`);

  captured = false;
  await pointer("pointerdown", at(0.5));
  await pointer("pointerup", at(0.6));
  check(shown() === 60 && sent[sent.length - 1] === 60, `正常松手按松手的位置算（实际 ${shown()}%）`);

  const still = () => dragging[dragging.length - 1];
  await pointer("pointerdown", at(0.5));
  await pointer("pointermove", at(0.7));
  await pointer("lostpointercapture");
  check(still() === false && sent[sent.length - 1] === 70, `没有松手事件、只丢了捕获，也算拖动结束（实际最后发出 ${sent[sent.length - 1]}%）`);

  await pointer("pointerdown", at(0.5));
  const count = dragging.length;
  for (const type of ["pointerdown", "pointermove", "pointerup"]) {
    slider.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: POINTER_ID + 1, clientY: at(0.9) }));
    await nextFrame();
  }
  check(still() === true && dragging.length === count && shown() === 50, `第二根手指按下又抬起，不影响正在拖的那根（实际 ${shown()}%）`);

  flushSync(() => setSettable(false));
  check(await until(() => still() === false), "拖动中变成不能调，也算拖动结束");
  flushSync(() => setSettable(true));
}

try {
  flushSync(() => createRoot(host).render(<Volume />));
  await runChecks();
  report.style.cssText = "width: 112px; height: 112px";
  host.after(report);
  const reportRoot = createRoot(report);
  flushSync(() => reportRoot.render(<I18nProvider><LevelsWidget /></I18nProvider>));
  await runReportChecks();
  reportRoot.unmount();
  report.remove();
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  results.dataset.result = "failed";
  console.error(error);
}
