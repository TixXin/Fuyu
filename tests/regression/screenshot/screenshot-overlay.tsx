import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { ScreenshotOverlay } from "../../../src/desktop/ui/windows/screenshot/ScreenshotOverlay";
import { checkTranslationFailures } from "./inPlaceFailures";
import { drag, key, overlay, pointer, typeInto } from "./screenshotOverlayInput";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });

const WIDTH = window.innerWidth;
const HEIGHT = window.innerHeight;
const calls: { command: string; payload: unknown; headers: Record<string, string> }[] = [];
let qrCodes: { text: string; x: number; y: number; width: number; height: number }[] = [];
let ocrWords: { text: string; x: number; y: number; width: number; height: number }[][] = [];
let translateAnswer = (_text: string): string => "你好，世界";
mockIPC((command, payload) => {
  switch (command) {
    case "screenshot_find_words": return ocrWords;
    case "has_translation_secret": return true;
    case "translate_text": return translateAnswer((payload as { text: string }).text);
    case "screenshot_read_qr": return qrCodes;
    case "screenshot_session": return { id: 1, mode: "region", width: WIDTH, height: HEIGHT, underPointer: true };
    case "screenshot_frame": return new Uint8Array(WIDTH * HEIGHT * 4).map((_, index) => (index % 4 === 3 ? 255 : 128)).buffer;
    case "screenshot_targets": return [];
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows("screenshot-0");
type Internals = { invoke: (command: string, payload: unknown, options?: { headers?: Record<string, string> }) => Promise<unknown> };
const internals = (window as unknown as { __TAURI_INTERNALS__: Internals }).__TAURI_INTERNALS__;
const mockedInvoke = internals.invoke;
internals.invoke = (command, payload, options) => {
  calls.push({ command, payload, headers: options?.headers ?? {} });
  if (command === "plugin:event|listen" && (payload as { event?: string }).event === "screenshot-targets") {
    return new Promise((resolve) => setTimeout(resolve, 30)).then(() => mockedInvoke(command, payload, options)).then((handle) => {
      calls.push({ command: "listening:screenshot-targets", payload: null, headers: {} });
      return handle;
    });
  }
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
const button = (label: string) => document.querySelector<HTMLButtonElement>(`.screenshot-overlay__toolbar button[aria-label="${label}"]`);
const click = (label: string) => act(async () => { button(label)!.click(); });
const layerPixel = (x: number, y: number) => {
  const data = document.querySelector<HTMLCanvasElement>(".screenshot-overlay__annotations")!.getContext("2d")!.getImageData(x, y, 1, 1).data;
  return [data[0], data[1], data[2], data[3]];
};
const isRed = ([r, g, b, a]: number[]) => a > 200 && r > 200 && g < 90 && b < 90;
const last = (command: string) => [...calls].reverse().find((call) => call.command === command);

async function runChecks() {
  try {
    for (let tries = 0; tries < 50 && !calls.some((call) => call.command === "screenshot_overlay_ready"); tries += 1) await wait(20);
    check(document.querySelector<HTMLCanvasElement>(".screenshot-overlay__picture")?.width === WIDTH, "The frozen picture is drawn at the monitor's size, then the overlay says it is ready");
    const ownListen = (event: string) => {
      const target = (calls.find((call) => call.command === "plugin:event|listen" && (call.payload as { event?: string }).event === event)?.payload as { target?: { kind?: string; label?: string } } | undefined)?.target;
      return target?.kind === "WebviewWindow" && target.label === "screenshot-0";
    };
    check(ownListen("screenshot-session"), "Each overlay listens only for its own screen's session, so another screen's size cannot replace its own");
    check(ownListen("screenshot-targets") && ownListen("screenshot-long-progress"), "…and only for its own targets and long-screenshot progress");
    for (let tries = 0; tries < 50 && !calls.some((call) => call.command === "screenshot_targets"); tries += 1) await wait(20);
    const firstRead = calls.findIndex((call) => call.command === "screenshot_targets");
    check(firstRead > calls.findIndex((call) => call.command === "listening:screenshot-targets") && calls.some((call) => call.command === "listening:screenshot-targets"), "The overlay reads its window targets only once it is listening for them, so targets that arrive in between are not lost");
    const sheet = () => document.querySelector<HTMLElement>(".screenshot-sheet");
    check(sheet()?.textContent?.includes("复制颜色") && sheet()?.textContent?.includes("标注工具") && sheet()?.textContent?.includes("删除选中标注"), "The cheat sheet lists the selecting, finishing and tool keys");
    const sheetBefore = { text: sheet()!.textContent, width: sheet()!.offsetWidth, height: sheet()!.offsetHeight };
    check(sheet()!.offsetLeft === 12 && sheet()!.offsetTop + sheet()!.offsetHeight === HEIGHT - 12, "…in the bottom-left corner by default");

    const leaveScreen = async () => { await act(async () => { overlay().dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: null })); }); return calls.filter((call) => call.command === "screenshot_overlay_pointer_left").length; };
    check(await leaveScreen() === 1, "With nothing chosen, the pointer leaving this screen hands the keyboard to the screen under it, so a Mac frames windows there without a click");
    await drag([40, 40], [240, 200]);
    check(document.querySelectorAll(".screenshot-overlay__toolbar button[aria-pressed]:not(.screenshot-overlay__sheet-toggle)").length === 12, "A chosen region gets the toolbar with the twelve annotation tools");
    check(await leaveScreen() === 1, "…but once a region is chosen here the keyboard stays with its toolbar");
    check(button("撤销（Ctrl+Z）")?.disabled && button("重做（Ctrl+Y）")?.disabled, "Undo and redo start disabled");
    const sizeLabel = () => document.querySelector<HTMLButtonElement>("button.screenshot-overlay__size--edit");
    const selectionStyle = () => document.querySelector(".screenshot-overlay__selection")?.getAttribute("style") ?? "";
    const typeSize = async (width: string, height: string, finish: string) => {
      await act(async () => { sizeLabel()!.click(); });
      const [w, h] = [...document.querySelectorAll<HTMLInputElement>(".screenshot-overlay__size-input")];
      await act(async () => {
        for (const [box, text] of [[w, width], [h, height]] as const) {
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(box, text);
          box.dispatchEvent(new Event("input", { bubbles: true }));
        }
      });
      await key({ key: finish }, document.querySelectorAll<HTMLInputElement>(".screenshot-overlay__size-input")[1]);
    };
    check(sizeLabel()?.textContent === "200 × 160", "The size label above the selection is a button");
    const sizeFinishes = calls.filter((call) => call.command === "screenshot_finish").length;
    await typeSize("320", "180", "Enter");
    check(selectionStyle().includes("width: 320px") && selectionStyle().includes("height: 180px") && selectionStyle().includes("left: 40px") && sizeLabel()?.textContent === "320 × 180", "Typing a width and height and pressing Enter sizes the selection from its top-left corner");
    check(calls.filter((call) => call.command === "screenshot_finish").length === sizeFinishes, "…and that Enter does not copy");
    await typeSize("99", "99", "Escape");
    check(selectionStyle().includes("width: 320px") && overlay() && sizeLabel(), "Esc in the size fields drops the typed size and leaves the screenshot open");
    await act(async () => {
      overlay().dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: 360, clientY: 220, button: 0, pointerId: 1, isPrimary: true }));
      overlay().dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: 440, clientY: 220, button: 0, pointerId: 1, isPrimary: true, shiftKey: true }));
      overlay().dispatchEvent(new PointerEvent("pointerup", { bubbles: true, clientX: 440, clientY: 220, button: 0, pointerId: 1, isPrimary: true, shiftKey: true }));
    });
    check(selectionStyle().includes("width: 400px") && selectionStyle().includes("height: 225px"), "Shift while dragging a corner keeps the selection's shape");
    await typeSize("200", "160", "Enter");
    check(selectionStyle().includes("width: 200px") && selectionStyle().includes("height: 160px"), "…and the typed size puts it back");
    ocrWords = [[{ text: "Hello", x: 60, y: 80, width: 60, height: 20 }, { text: "world", x: 126, y: 80, width: 60, height: 20 }]];
    const inPlaceButton = () => document.querySelector<HTMLButtonElement>('.screenshot-overlay__toolbar button[aria-label^="原位翻译"], .screenshot-overlay__toolbar button[aria-label="显示原图对照"], .screenshot-overlay__toolbar button[aria-label="显示译文"], .screenshot-overlay__toolbar button[aria-label="再译没译出来的几段"], .screenshot-overlay__toolbar button[aria-label="正在翻译…"]');
    check(inPlaceButton()?.getAttribute("aria-label") === "原位翻译（只发识别出的文字）", "The toolbar offers translating in place and says only the text is sent");
    await act(async () => { inPlaceButton()!.click(); });
    for (let tries = 0; tries < 50 && inPlaceButton()?.getAttribute("aria-label") !== "显示原图对照"; tries += 1) await wait(20);
    const translated = calls.find((call) => call.command === "translate_text");
    check(JSON.stringify(translated?.payload).includes('"text":"Hello world"') && !JSON.stringify(translated?.payload).includes("data:image"), "It reads the words on this machine and sends only the text to the translation service");
    check(inPlaceButton()?.getAttribute("aria-pressed") === "true", "Once translated, the same button offers the original for comparison");
    const [r, g, b, a] = layerPixel(184, 79);
    check(a === 255 && Math.abs(r - 128) < 3 && Math.abs(g - 128) < 3 && Math.abs(b - 128) < 3, `The translation sits on a cover in the colour around the words`);
    await act(async () => { inPlaceButton()!.click(); });
    check(inPlaceButton()?.getAttribute("aria-label") === "显示译文" && layerPixel(184, 79)[3] === 0, "Show the original takes the covers away");
    await act(async () => { inPlaceButton()!.click(); });
    check(inPlaceButton()?.getAttribute("aria-label") === "显示原图对照" && layerPixel(184, 79)[3] === 255, "…and the translation comes back without asking again");
    check(calls.filter((call) => call.command === "translate_text").length === 1, "…so it is sent only once");
    await key({ key: "z", ctrlKey: true });
    check(inPlaceButton()?.getAttribute("aria-label") === "原位翻译（只发识别出的文字）" && layerPixel(184, 79)[3] === 0, "Undo removes the translation like any annotation");
    await checkTranslationFailures({ calls, check, wait, inPlaceButton, show: (words, answer) => { ocrWords = words ?? ocrWords; translateAnswer = answer; } });
    check(sheet()!.textContent === sheetBefore.text && sheet()!.offsetWidth === sheetBefore.width && sheet()!.offsetHeight === sheetBefore.height, "Choosing a region leaves the cheat sheet's content and size as they were");
    const head = sheet()!.querySelector<HTMLElement>(".screenshot-sheet__head")!;
    const grab = head.getBoundingClientRect();
    const onHead = (type: string, x: number, y: number) => act(async () => { head.dispatchEvent(new PointerEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0, pointerId: 1, isPrimary: true })); });
    await pointer("pointermove", grab.left + 40, grab.top + 10);
    check(!sheet()!.classList.contains("screenshot-sheet--faded"), "With the pointer on its title the sheet stays solid even next to the selection");
    await onHead("pointerdown", grab.left + 40, grab.top + 10);
    await onHead("pointermove", WIDTH - 60, 40);
    await onHead("pointerup", WIDTH - 60, 40);
    check(JSON.parse(localStorage.getItem("fuyu-screenshot-settings") ?? "{}").shortcutCorner === "tr" && sheet()!.offsetTop === 12, "After a region is chosen the sheet can still be dragged, and it snaps to the top-right corner");
    check(document.querySelector(".screenshot-overlay__selection")?.getAttribute("style")?.includes("left: 40px"), "…without touching the selection");
    const back = sheet()!.querySelector<HTMLElement>(".screenshot-sheet__head")!.getBoundingClientRect();
    await onHead("pointerdown", back.left + 40, back.top + 10);
    await onHead("pointermove", 30, HEIGHT - 30);
    await onHead("pointerup", 30, HEIGHT - 30);
    check(JSON.parse(localStorage.getItem("fuyu-screenshot-settings") ?? "{}").shortcutCorner === "bl", "Dragged back down it returns to the bottom-left corner");
    await key({ key: "?" });
    check(!sheet() && document.querySelector(".screenshot-sheet-pill") && JSON.parse(localStorage.getItem("fuyu-screenshot-settings") ?? "{}").shortcutPanel === "collapsed", "? collapses it to a small button and remembers that");
    check(!document.querySelector('.screenshot-overlay__toolbar button[aria-pressed="true"]:not(.screenshot-overlay__sheet-toggle)'), "…without picking a tool");
    await key({ key: "?" });
    check(sheet() && JSON.parse(localStorage.getItem("fuyu-screenshot-settings") ?? "{}").shortcutPanel === "open", "? again brings it back");
    check(button("快捷键（?）")?.getAttribute("aria-pressed") === "true", "The toolbar's shortcut button shows the sheet is open");
    await click("快捷键（?）");
    check(!sheet() && button("快捷键（?）")?.getAttribute("aria-pressed") === "false", "…and clicking it collapses the sheet");
    await click("快捷键（?）");
    check(sheet() && JSON.parse(localStorage.getItem("fuyu-screenshot-settings") ?? "{}").shortcutPanel === "open", "…and clicking again brings it back");
    for (let tries = 0; tries < 50 && !calls.some((call) => call.command === "screenshot_read_qr"); tries += 1) await wait(20);
    check(calls.some((call) => call.command === "screenshot_read_qr") && !document.querySelector(".screenshot-overlay__toolbar svg.lucide-qr-code"), "The settled selection is checked for QR codes; with none, nothing extra shows");
    await key({ key: "Enter" });
    const plain = last("screenshot_finish");
    check(plain?.headers["x-action"] === "copy" && plain.headers["x-left"] === "40" && plain.headers["x-width"] === "200" && plain.headers["x-height"] === "160", "Enter copies the region");
    check((plain?.payload as Uint8Array).byteLength === 0, "…without sending its pixels: the native side cuts them from the frozen picture");
    await key({ key: "s", ctrlKey: true });
    const saved = last("screenshot_finish");
    check(saved?.headers["x-action"] === "save" && decodeURIComponent(saved.headers["x-folder-name"]) === "浮屿截图", "Ctrl+S saves it, to the Pictures subfolder named in the current language");
    check(button("贴到屏幕上（T）") && button("保存（Ctrl+S）"), "The toolbar has pin and save buttons");
    check(!("x-beautify" in (plain?.headers ?? {})) && !("x-beautify" in (saved?.headers ?? {})), "Beautify is off by default, so copying and saving send no style");
    await click("美化（加背景、边距、圆角和阴影）");
    const beautifyPanel = () => document.querySelector<HTMLElement>(".screenshot-beautify");
    check(beautifyPanel()?.querySelectorAll(".screenshot-beautify__swatch").length === 8 && beautifyPanel()?.querySelector(".screenshot-beautify__thumb"), "The beautify button opens a panel with backgrounds and a preview");
    await act(async () => { beautifyPanel()!.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click(); });
    await act(async () => { beautifyPanel()!.querySelector<HTMLButtonElement>('button[aria-label="葡萄"]')!.click(); });
    await key({ key: "Enter" });
    const styled = last("screenshot_finish")?.headers["x-beautify"];
    const sent = styled ? JSON.parse(decodeURIComponent(styled)) : null;
    check(sent?.background === "grape" && sent.padding === 48 && sent.shadow === true && sent.ratio === "free", "With it ticked, copying sends the chosen style for the native side to draw");
    check(JSON.parse(localStorage.getItem("fuyu-screenshot-beautify") ?? "{}").enabled === true && JSON.parse(localStorage.getItem("fuyu-screenshot-beautify") ?? "{}").background === "grape", "…and the style is remembered for next time");
    await act(async () => { beautifyPanel()!.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click(); });
    await click("美化（加背景、边距、圆角和阴影）");
    check(!beautifyPanel() && !button("美化（加背景、边距、圆角和阴影）")?.hasAttribute("aria-pressed"), "Unticked and closed, the button goes back to plain");
    await click("识别文字");
    check(last("screenshot_finish")?.headers["x-action"] === "text", "Read text sends the region to OCR");
    await click("录屏（3 秒后开始录这个区域，标注不会录进去）");
    const recorded = last("screenshot_finish");
    check(recorded?.headers["x-action"] === "record" && recorded.headers["x-width"] === "200" && decodeURIComponent(recorded.headers["x-folder-name"]) === "浮屿录屏", "The record button records the chosen region into the recordings folder");

    await click("矩形（R）");
    check(button("矩形（R）")?.getAttribute("aria-pressed") === "true" && document.querySelectorAll(".screenshot-overlay__swatch").length === 8, "Choosing the rectangle shows the colours and thicknesses");
    const bar = document.querySelector<HTMLElement>(".screenshot-overlay__toolbar")!.getBoundingClientRect();
    check(bar.left >= 0 && bar.right <= WIDTH, "The toolbar, wider than this small selection, stays on the monitor");
    await drag([60, 60], [120, 120]);
    check(isRed(layerPixel(60, 90)), "A drag inside the selection draws a red rectangle");
    check(document.querySelector(".screenshot-overlay__selection")?.getAttribute("style")?.includes("left: 40px"), "…without moving the selection");
    check(!isRed(layerPixel(20, 20)), "Nothing is drawn outside the selection");
    check((last("screenshot_overlay_unsaved")?.payload as { unsaved?: boolean } | undefined)?.unsaved === true, "A drawn mark is reported as unsaved, so the global Esc fallback asks before closing");
    await act(async () => { await emit("screenshot-escape-confirm", 1); });
    check(document.querySelector("[data-screenshot-quit-prompt]")?.textContent?.startsWith("还有没保存的标注：再按 Esc 放弃"), "When the Esc fallback asks, the overlay shows how to discard or save");

    await key({ key: "z", ctrlKey: true });
    check(layerPixel(60, 90)[3] === 0, "Ctrl+Z takes the rectangle away");
    await key({ key: "y", ctrlKey: true });
    check(isRed(layerPixel(60, 90)), "Ctrl+Y brings it back");

    await click("不填充（点一下改成半透明填充）");
    check(button("半透明填充（点一下改成实心）")?.getAttribute("aria-pressed") === "true", "The fill button turns on a see-through fill for rectangles");
    await drag([150, 60], [210, 110]);
    const inside = layerPixel(180, 85);
    check(inside[0] > 200 && inside[3] > 40 && inside[3] < 120, "A rectangle drawn with it is filled with a see-through red");
    await key({ key: "z", ctrlKey: true });
    await click("半透明填充（点一下改成实心）");
    await click("实心填充（点一下改成不填充）");
    check(button("不填充（点一下改成半透明填充）")?.getAttribute("aria-pressed") === "false", "Two more clicks go through solid and back to no fill");

    await click("文字（I）");
    await pointer("pointerdown", 100, 150);
    await pointer("pointerup", 100, 150);
    await wait(10);
    const box = document.querySelector<HTMLTextAreaElement>(".screenshot-overlay__text-input");
    check(box, "A click with the text tool opens a text box there");
    await typeInto(box!, "截图");
    await key({ key: "Enter" }, box!);
    check(!document.querySelector(".screenshot-overlay__text-input"), "Enter keeps the text and closes the box");
    let drawn = false;
    for (let x = 100; x < 140 && !drawn; x += 1) drawn = isRed(layerPixel(x, 160));
    check(drawn, "…and the text is drawn where the box was");

    await pointer("pointerdown", 150, 175);
    await pointer("pointerup", 150, 175);
    await wait(10);
    const second = document.querySelector<HTMLTextAreaElement>(".screenshot-overlay__text-input");
    await key({ key: "Escape" }, second!);
    check(!document.querySelector(".screenshot-overlay__text-input") && !last("screenshot_cancel"), "Esc in a text box drops it without leaving the screenshot");

    await click("序号（N）");
    await pointer("pointerdown", 210, 70);
    await pointer("pointerup", 210, 70);
    check(isRed(layerPixel(205, 70)), "A click with the number tool places a badge");

    await act(async () => { overlay().dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 150, clientY: 150 })); });
    check(!document.querySelector('.screenshot-overlay__toolbar button[aria-pressed="true"]:not(.screenshot-overlay__sheet-toggle)') && document.querySelector(".screenshot-overlay__selection"), "A right click turns the tool off and keeps the selection");

    const isBlue = ([r, g, b, a]: number[]) => a > 200 && r < 60 && g > 100 && b > 200;
    const picked = () => document.querySelector(".screenshot-overlay__picked");
    await pointer("pointerdown", 60, 90);
    await pointer("pointerup", 60, 90);
    check(picked() && document.querySelectorAll(".screenshot-overlay__picked-handle").length === 4, "Without a tool, a click on the rectangle's outline selects it and shows its corner handles");
    check(document.querySelectorAll(".screenshot-overlay__swatch").length === 8 && button("删除这个标注（Delete）"), "…and the toolbar offers its colours, thicknesses and a delete button");
    check(button("中")?.getAttribute("aria-pressed") === "true", "…with its own thickness marked");
    await drag([60, 90], [70, 90]);
    check(!isRed(layerPixel(60, 90)) && isRed(layerPixel(70, 90)), "Dragging it moves the rectangle");
    check(document.querySelector(".screenshot-overlay__selection")?.getAttribute("style")?.includes("left: 40px"), "…not the selection");
    await click("颜色 #0A84FF");
    check(isBlue(layerPixel(70, 90)), "A colour swatch recolours the selected rectangle");
    await key({ key: "z", ctrlKey: true });
    check(isRed(layerPixel(70, 90)), "Ctrl+Z undoes the colour change");
    await key({ key: "z", ctrlKey: true });
    check(isRed(layerPixel(60, 90)) && !isRed(layerPixel(70, 90)), "…and then the move");
    await pointer("pointerdown", 210, 70);
    await pointer("pointerup", 210, 70);
    await key({ key: "Delete" });
    check(layerPixel(205, 70)[3] === 0 && !picked() && !last("screenshot_cancel"), "Delete removes the selected badge");
    await key({ key: "z", ctrlKey: true });
    check(isRed(layerPixel(205, 70)), "…and Ctrl+Z brings it back");
    const finishedBefore = calls.filter((call) => call.command === "screenshot_finish").length;
    await act(async () => { overlay().dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, clientX: 108, clientY: 162 })); });
    await wait(10);
    const again = document.querySelector<HTMLTextAreaElement>(".screenshot-overlay__text-input");
    check(again?.value === "截图" && calls.filter((call) => call.command === "screenshot_finish").length === finishedBefore, "Double-clicking the text opens it again for editing");
    await key({ key: "Escape" }, again!);
    let still = false;
    for (let x = 100; x < 140 && !still; x += 1) still = isRed(layerPixel(x, 160));
    check(!document.querySelector(".screenshot-overlay__text-input") && still, "…and Esc leaves it as it was");

    const tool = (label: string) => document.querySelector(`.screenshot-overlay__toolbar button[aria-label^="${label}"]`)?.getAttribute("aria-pressed") === "true";
    await key({ key: "l" });
    check(tool("直线"), "L picks the line tool");
    await pointer("pointerdown", 140, 100);
    await act(async () => { overlay().dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: 230, clientY: 107, button: 0, pointerId: 1, isPrimary: true, shiftKey: true })); });
    await wait(30);
    await pointer("pointerup", 230, 107);
    check(isRed(layerPixel(225, 100)) && !isRed(layerPixel(225, 106)), "With Shift held the line snaps level");
    await key({ key: "b" });
    check(tool("模糊"), "B picks blur");
    check(document.querySelectorAll(".screenshot-overlay__swatch").length === 0, "…which has thicknesses but no colours");
    await drag([150, 190], [190, 196]);
    const blurred = layerPixel(170, 193);
    check(blurred[3] === 255 && Math.abs(blurred[0] - 128) <= 2, `Blur covers its box with the softened picture (${blurred.join()})`);
    await key({ key: "s" });
    check(tool("聚光灯") && !document.querySelector(".screenshot-overlay__size-dot"), "S picks the spotlight, with no colour or thickness to choose");
    await drag([150, 125], [200, 145]);
    check(layerPixel(170, 135)[3] === 0 && layerPixel(230, 135)[3] > 100 && layerPixel(20, 20)[3] === 0, "The spotlight leaves its box clear and dims the rest of the selection, not beyond it");
    for (let step = 0; step < 3; step += 1) await key({ key: "z", ctrlKey: true });
    check(layerPixel(230, 135)[3] === 0 && !isRed(layerPixel(225, 100)), "Undo takes the three away again");
    await act(async () => { overlay().dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 150, clientY: 150 })); });

    await key({ key: "Enter" });
    const annotated = last("screenshot_finish");
    const composed = annotated?.payload as Uint8Array | undefined;
    const patch = ["x-patch-left", "x-patch-top", "x-patch-width", "x-patch-height"].map((name) => Number(annotated?.headers[name]));
    const [patchLeft, patchTop, patchWidth, patchHeight] = patch;
    check(composed instanceof Uint8Array && composed.byteLength === patchWidth * patchHeight * 4 && patchWidth * patchHeight < 200 * 160, `With annotations Enter sends only the part they cover, as raw pixels (${patch.join(", ")})`);
    check(annotated?.headers["x-width"] === "200" && patchLeft + patchWidth <= 200 && patchTop + patchHeight <= 160, "…inside the selection, which the native side cuts itself");
    const at = (x: number, y: number) => {
      const index = ((y - 40 - patchTop) * patchWidth + (x - 40 - patchLeft)) * 4;
      return Array.from(composed!.slice(index, index + 4));
    };
    check(isRed(at(60, 90)) && at(80, 90).join() === "128,128,128,255", `…the rectangle drawn on the frozen picture (${at(60, 90).join()} / ${at(80, 90).join()})`);

    await key({ key: "t" });
    const pinned = last("screenshot_finish");
    check(pinned?.headers["x-action"] === "pin" && pinned.headers["x-left"] === "40" && pinned.headers["x-top"] === "40", "T pins it where the selection is");
    check(!document.querySelector(".screenshot-overlay__toolbar") && !document.querySelector(".screenshot-overlay__handle"), "…and while the pin takes over, only the picture stays: no toolbar, no handles");

    const before = calls.filter((call) => call.command === "screenshot_finish").length;
    await act(async () => { await emit("screenshot-ended"); });
    const frozen = document.querySelector<HTMLCanvasElement>(".screenshot-overlay__picture");
    check(frozen?.width === 0 && frozen.height === 0 && !document.querySelector(".screenshot-overlay__selection") && !document.querySelector(".screenshot-overlay__annotations"), "When a screenshot ends the kept window drops the frozen screen, the selection and the marks, so a hidden window holds no old picture");
    await act(async () => { await emit("screenshot-session", { id: 2, mode: "copy", width: WIDTH, height: HEIGHT, underPointer: true }); });
    for (let tries = 0; tries < 50 && calls.filter((call) => call.command === "screenshot_overlay_ready").length < 2; tries += 1) await wait(20);
    check(document.querySelector(".screenshot-overlay__hint")?.textContent?.includes("选好就复制"), "Ctrl+Shift+2 says the region is copied once chosen");
    await drag([300, 100], [400, 180]);
    const quick = calls.filter((call) => call.command === "screenshot_finish");
    check(quick.length === before + 1 && quick[quick.length - 1].headers["x-action"] === "copy", "…copies it as the drag ends");
    check(!document.querySelector(".screenshot-overlay__toolbar"), "…without the toolbar");

    await act(async () => { await emit("screenshot-ended"); });
    await act(async () => { await emit("screenshot-session", { id: 3, mode: "region", width: WIDTH, height: HEIGHT, underPointer: true }); });
    for (let tries = 0; tries < 50 && calls.filter((call) => call.command === "screenshot_overlay_ready").length < 3; tries += 1) await wait(20);
    await drag([60, 60], [260, 300]);
    await click("长截图（自动往下滚动拼接，也可以自己滚）");
    const longStart = last("screenshot_finish");
    check(longStart?.headers["x-action"] === "long" && longStart.headers["x-width"] === "200", "The long-screenshot button sends the selection off to be scrolled");
    check(document.querySelector(".screenshot-overlay__toolbar"), "…and nothing goes away until the native side starts");
    await act(async () => { await emit("screenshot-long", "screenshot-0"); });
    await wait(30);
    const ready = document.querySelector<HTMLElement>(".long-shot-bar");
    check(ready?.classList.contains("long-shot-bar--ready") && ready.querySelector('button[aria-label="开始自动滚动（空格）"]') && !calls.some((call) => call.command === "screenshot_long_pause"), "The long screenshot waits for Space or ▶ instead of scrolling by itself");
    const turnButton = ready!.querySelector<HTMLButtonElement>('button[aria-label^="改成横向拼接"]');
    check(turnButton, "Before it starts, the bar offers to stitch sideways");
    await act(async () => { turnButton!.click(); });
    check(calls.some((call) => call.command === "screenshot_long_direction"), "…which asks the native side to turn");
    await act(async () => { await emit("screenshot-long-progress", { state: "ready", height: 300, frames: 1, preview: null, horizontal: true }); });
    await wait(30);
    check(ready!.querySelector(".long-shot-bar__height")?.textContent === "宽 300 px" && ready!.querySelector('button[aria-pressed="true"][aria-label^="改回竖向拼接"]'), "Turned sideways, it counts the width and the same button turns it back");
    await act(async () => { await emit("screenshot-long-progress", { state: "scrolling", height: 1240, frames: 3, preview: null }); });
    await wait(30);
    const longBar = document.querySelector<HTMLElement>(".long-shot-bar");
    check(longBar && overlay().classList.contains("screenshot-overlay--long") && document.querySelector(".screenshot-overlay__selection--long"), "Once it starts, the frame stays on screen with its own control bar");
    check(!longBar!.querySelector('button[aria-label^="改成横向拼接"], button[aria-label^="改回竖向拼接"]'), "Once screens are stitched the direction stays as it is");
    check(!document.querySelector(".screenshot-overlay__toolbar") && !document.querySelector(".screenshot-overlay__handle"), "…in place of the toolbar and the handles");
    check(getComputedStyle(document.querySelector(".screenshot-overlay__picture")!).visibility === "hidden", "…and the frozen picture steps aside so the live page shows through");
    check(longBar!.textContent?.includes("1,240") && longBar!.textContent?.includes("3 屏"), "The bar shows the height so far and how many screens");
    check(calls.some((call) => call.command === "screenshot_long_bar"), "…and tells the native side where it is, so it can be clicked");
    await act(async () => { longBar!.querySelector<HTMLButtonElement>('button[aria-label="暂停自动滚动（空格）"]')!.click(); });
    check(calls.some((call) => call.command === "screenshot_long_pause"), "Pause asks the native side to stop scrolling");
    await act(async () => { await emit("screenshot-long-progress", { state: "end", height: 2400, frames: 5, preview: null }); });
    check(longBar!.classList.contains("long-shot-bar--end") && longBar!.querySelector('button[aria-label="继续自动滚动（空格）"]'), "At the end it says so and offers to resume");
    const finishes = calls.filter((call) => call.command === "screenshot_finish").length;
    await key({ key: "Enter" });
    const ended = calls.filter((call) => call.command === "screenshot_long_end");
    check(ended.length === 1 && JSON.stringify(ended[0].payload).includes('"action":"copy"'), "Enter finishes and copies the long picture");
    check(calls.filter((call) => call.command === "screenshot_finish").length === finishes, "…without the overlay's own Enter copying the frozen selection");

    await act(async () => { await emit("screenshot-ended"); });
    qrCodes = [
      { text: "https://example.com/some/long/path?with=query", x: 80, y: 80, width: 60, height: 60 },
      { text: "浮屿 二维码", x: 160, y: 80, width: 60, height: 60 },
    ];
    await act(async () => { await emit("screenshot-session", { id: 4, mode: "region", width: WIDTH, height: HEIGHT, underPointer: true }); });
    for (let tries = 0; tries < 50 && calls.filter((call) => call.command === "screenshot_overlay_ready").length < 4; tries += 1) await wait(20);
    await drag([60, 60], [260, 200]);
    for (let tries = 0; tries < 50 && !button("识别到 2 个二维码"); tries += 1) await wait(20);
    check(button("识别到 2 个二维码"), "With QR codes in the selection the toolbar offers a QR button");
    await click("识别到 2 个二维码");
    const items = [...document.querySelectorAll(".screenshot-overlay__qr-item")];
    check(items.length === 2 && items[0].textContent?.includes("https://example.com/some/long/path?with=query"), "It lists each code with the full link shown before anything opens");
    check(items[0].textContent?.includes("打开链接") && !items[1].textContent?.includes("打开链接") && items[1].textContent?.includes("复制"), "…a link can be opened or copied, plain text only copied");
    await act(async () => { items[0].querySelector<HTMLButtonElement>(".screenshot-overlay__qr-button")!.click(); });
    await wait(20);
    const opened = calls.find((call) => call.command === "plugin:opener|open_url");
    check(JSON.stringify(opened?.payload).includes("https://example.com/some/long/path?with=query") && last("screenshot_cancel"), "Open link hands the link to the system browser and ends the screenshot");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
