import { act } from "react";

export const overlay = () => document.querySelector<HTMLElement>(".screenshot-overlay")!;
export const pointer = (type: string, x: number, y: number, button = 0) =>
  act(async () => { overlay().dispatchEvent(new PointerEvent(type, { bubbles: true, clientX: x, clientY: y, button, pointerId: 1, isPrimary: true })); });
export const drag = async (from: [number, number], to: [number, number]) => {
  await pointer("pointerdown", ...from);
  await pointer("pointermove", (from[0] + to[0]) / 2, (from[1] + to[1]) / 2);
  await pointer("pointermove", ...to);
  await pointer("pointerup", ...to);
};
export const key = (init: KeyboardEventInit, target: EventTarget = window) => act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init })); });
export const typeInto = (box: HTMLTextAreaElement, text: string) => act(async () => {
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(box, text);
  box.dispatchEvent(new Event("input", { bubbles: true }));
});
