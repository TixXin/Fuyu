import { useState } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/features/system-levels/plugin/levelsWidget.css";
import { LevelSlider } from "../../../src/desktop/ui/features/system-levels/plugin/levelSlider";

const POINTER_ID = 1;
const host = document.getElementById("widget")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
const sent: number[] = [];
const dragging: boolean[] = [];

function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}

const nextFrame = () => new Promise((resolve) => requestAnimationFrame(resolve));

function Volume() {
  const [level, setLevel] = useState(0.2);
  return (
    <LevelSlider
      level={level}
      label="音量"
      title="音量"
      settable
      sendEveryMs={60_000}
      onLevel={setLevel}
      onSend={(next) => sent.push(Math.round(next * 100))}
      onDragging={(next) => dragging.push(next)}
    >
      {null}
    </LevelSlider>
  );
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
  const pointer = async (type: string, clientY = 0) => {
    slider.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: POINTER_ID, clientY }));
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
  await pointer("pointerdown", at(0.5));
  await pointer("pointerup", at(0.6));
  check(shown() === 60 && sent[sent.length - 1] === 60, `正常松手按松手的位置算（实际 ${shown()}%）`);
}

try {
  flushSync(() => createRoot(host).render(<Volume />));
  await runChecks();
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  results.dataset.result = "failed";
  console.error(error);
}
