import { act } from "react";

type Check = (condition: unknown, message: string) => void;

const names = (selector: string) => [...document.querySelectorAll(`${selector} .lane-chip .layout-chip__name`)].map((name) => name.textContent).join("|");
const lane = (name: string) => names(`.collapsed-lanes__lane[data-lane='${name}']`);
const off = () => names(".collapsed-lanes__off");
const chip = (item: string) => document.querySelector<HTMLElement>(`.lane-chip[data-item='${item}']`);
const button = (label: string) => document.querySelector<HTMLButtonElement>(`.collapsed-lanes button[aria-label="${label}"]`);
const saved = () => JSON.parse(localStorage.getItem("fuyu-collapsed-items") ?? "null") as { items: { id: string; zone: string; hidden?: boolean; shelf?: boolean }[] } | null;
const savedItem = (id: string) => saved()?.items.find((item) => item.id === id);
const toast = () => document.querySelector(".lane-toast span")?.textContent;
const more = () => document.querySelector(".island-bar-preview__more")?.textContent;
const press = (target: Element, key: string, extra: KeyboardEventInit = {}) =>
  act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...extra })); });
const pointer = (type: string, target: EventTarget, x: number, y: number) =>
  target.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, button: 0, buttons: type === "pointerup" ? 0 : 1, pointerId: 7, clientX: x, clientY: y }));
const middle = (element: Element) => {
  const box = element.getBoundingClientRect();
  return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
};
const overflow = (ids: string[] | null) => act(async () => {
  if (ids) localStorage.setItem("fuyu-collapsed-overflow", JSON.stringify(ids));
  else localStorage.removeItem("fuyu-collapsed-overflow");
  window.dispatchEvent(new StorageEvent("storage", { key: "fuyu-collapsed-overflow" }));
});
const reset = () => act(async () => { document.querySelector<HTMLButtonElement>(".collapsed-lanes__reset")!.click(); });

async function checkKeyboard(check: Check) {
  await press(chip("mail")!, "ArrowLeft", { altKey: true });
  check(lane("center") === "中心图案|新邮件提醒" && savedItem("mail")?.zone === "center" && toast() === "「新邮件提醒」放在中间第 2 个" && document.querySelector(".lane-toast button"),
    "Alt+Left at the start of the right lane moves the item into the middle lane, saves it and offers an undo");
  await act(async () => { document.querySelector<HTMLButtonElement>(".lane-toast button")!.click(); });
  check(lane("center") === "中心图案" && savedItem("mail")?.zone === "right" && toast() === "已撤销", "Undo in the toast puts it back");
  await press(chip("session-count")!, " ");
  await press(chip("session-count")!, "ArrowDown");
  check(lane("shelf") === "会话数 / 会话环" && !savedItem("session-count")?.shelf, "Picked up with Space, the arrow keys move it in the lanes without saving yet");
  await press(chip("session-count")!, "Enter");
  check(savedItem("session-count")?.shelf === true && more() === "+1", "Enter drops it in the +N panel, saved, and the preview shows +1");
  await press(chip("session-count")!, " ");
  await press(chip("session-count")!, "ArrowUp");
  check(lane("shelf") === "" && lane("right").includes("会话数 / 会话环"), "Up takes it out of the panel back to its side while picked up");
  await press(chip("session-count")!, "Escape");
  check(lane("shelf") === "会话数 / 会话环" && savedItem("session-count")?.shelf === true, "Esc puts a picked-up item back where it was");
  await press(chip("status-light")!, "Delete");
  check(savedItem("status-light")?.hidden === true && off() === "浮屿水母|时钟|未读消息|电池|外设电量" && lane("left") === "", "Delete takes an item off the bar into the list below");
  await press(document.body, "z", { ctrlKey: true });
  check(!savedItem("status-light")?.hidden && lane("left") === "浮屿水母", "Ctrl+Z undoes it");
}

async function checkButtons(check: Check) {
  await act(async () => { button("把会话数 / 会话环拿下来")!.click(); });
  check(savedItem("session-count")?.hidden === true && savedItem("session-count")?.shelf === true && off().includes("会话数 / 会话环"), "× takes an item off and keeps where it was");
  await act(async () => { button("把会话数 / 会话环放上去")!.click(); });
  check(!savedItem("session-count")?.hidden && lane("shelf") === "会话数 / 会话环", "+ puts it back in the lane it came from");
  await act(async () => { chip("music")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 40, clientY: 40 })); });
  check(document.querySelector(".lane-menu [data-place='right']")?.hasAttribute("disabled") && document.querySelector(".lane-menu [data-place='off']"), "Right-click opens a menu with the current lane ticked");
  await act(async () => { document.querySelector<HTMLButtonElement>(".lane-menu [data-place='left']")!.click(); });
  check(lane("left") === "浮屿水母|音乐" && savedItem("music")?.zone === "left" && !document.querySelector(".lane-menu"), "Choosing a lane in the menu moves the item there");
  await reset();
  check(saved() === null && lane("left") === "浮屿水母" && lane("shelf") === "", "Reset to default clears the saved layout");
}

async function checkDrag(check: Check) {
  const list = document.querySelector(".collapsed-lanes__lane[data-lane='left'] .collapsed-lanes__list")!.getBoundingClientRect();
  const start = middle(chip("timer")!.querySelector(".layout-chip__name")!);
  const end = { x: list.right - 6, y: list.top + list.height / 2 };
  await act(async () => { pointer("pointerdown", chip("timer")!, start.x, start.y); pointer("pointermove", window, end.x, end.y); });
  check(document.querySelector(".lane-ghost") && lane("left") === "浮屿水母|计时器" && saved() === null && document.querySelector(".collapsed-lanes__lane[data-lane='left'][data-over='drop']"),
    "Dragging a chip shows a ghost and previews the drop live without saving");
  await act(async () => { pointer("pointerup", window, end.x, end.y); });
  check(!document.querySelector(".lane-ghost") && savedItem("timer")?.zone === "left" && lane("left") === "浮屿水母|计时器", "Letting go saves the new place");
  const center = document.querySelector(".collapsed-lanes__lane[data-lane='center'] .collapsed-lanes__list")!;
  const target = middle(center);
  const from = middle(chip("music")!.querySelector(".layout-chip__name")!);
  await act(async () => { pointer("pointerdown", chip("music")!, from.x, from.y); pointer("pointermove", window, target.x, target.y); });
  check(document.querySelector(".collapsed-lanes__lane[data-lane='center'][data-over='drop']") && lane("center").includes("音乐"),
    "The middle lane accepts other items and previews the drop live");
  await act(async () => { pointer("pointerup", window, target.x, target.y); });
  check(savedItem("music")?.zone === "center" && !document.querySelector(".lane-ghost"), "Dropping on the middle lane saves the item there");
  await reset();
}

async function checkNotch(check: Check) {
  const notch = async (value: { width: number; height: number } | null) => act(async () => {
    await (await import("@tauri-apps/api/event")).emit("island-notch-changed", value);
    await new Promise((resolve) => setTimeout(resolve, 50));
  });
  await overflow(["timer"]);
  await notch({ width: 200, height: 32 });
  const wings = [...document.querySelectorAll(".island-bar-preview[data-notch] .island-bar-preview__wing")];
  const itemsIn = (wing: Element | undefined) => [...wing?.querySelectorAll("[data-item]") ?? []].map((item) => item.getAttribute("data-item"));
  check(wings.length === 2 && document.querySelector(".island-bar-preview__wing + .island-bar-preview__notch + .island-bar-preview__wing")
    && itemsIn(wings[0]).join("|") === "status-light" && itemsIn(wings[1])[0] === "center" && itemsIn(wings[1]).includes("mail")
    && !document.querySelector(".island-bar-preview__text") && wings[0].querySelector(".island-bar-preview__more")?.textContent === "+1",
    "In notch mode the preview hangs from the top with the camera in the middle: left items on the left, the center pattern leading the right, no text, +N on the emptier side");
  check(document.querySelector(".collapsed-lanes__lane[data-lane='center'] .collapsed-lanes__lane-hint")?.textContent === "刘海右边最前"
    && document.querySelector(".collapsed-lanes__lane[data-lane='left'] .collapsed-lanes__lane-hint")?.textContent === "刘海左边",
    "The lanes say where things go around the notch");
  await notch(null);
  await overflow(null);
  check(!document.querySelector(".island-bar-preview[data-notch]") && document.querySelector(".collapsed-lanes__lane[data-lane='left'] .collapsed-lanes__lane-hint")?.textContent === "摘要左边",
    "Without a notch the bar preview and hints go back to the pill");
}

async function checkMirror(check: Check) {
  const frame = (shown: boolean) => ({
    shown,
    form: "bar",
    width: 300,
    height: 38,
    html: shown ? `<section class="island" onclick="window.mirrorRan = true" style="position: relative; width: 300px; height: 38px; border-radius: 19px; background-color: rgb(12, 34, 56);"><b style="position: absolute; left: 14px; top: 14px; width: 10px; height: 10px;"></b><script>window.mirrorRan = true</script></section>` : "",
    items: [{ id: "status-light", box: { left: 14, top: 14, width: 10, height: 10 } }, { id: "mail", box: { left: 240, top: 8, width: 22, height: 22 } }, { id: "update", box: { left: 26, top: 8, width: 10, height: 10 } }, { id: "not-listed", box: { left: 270, top: 8, width: 10, height: 10 } }],
    more: null,
    middle: { left: 40, top: 0, width: 180, height: 38 },
    center: null,
  });
  const send = (shown: boolean) => act(async () => {
    await (await import("@tauri-apps/api/event")).emit("island-mirror-frame", frame(shown));
    await new Promise((resolve) => setTimeout(resolve, 50));
  });
  const hit = (item: string) => document.querySelector<HTMLElement>(`.bar-mirror__item[data-item='${item}']`);
  await reset();
  await act(async () => {
    await (await import("@tauri-apps/api/event")).emit("island-mirror-frame", { ...frame(false), miss: "big" });
    await new Promise((resolve) => setTimeout(resolve, 50));
  });
  check(!document.querySelector(".island-bar-preview[data-mirror]") && document.querySelector(".island-bar-preview__caption[data-miss='big']")?.textContent === "岛现在的样子太复杂，没法照原样画，这里是示意图",
    "When the island says its bar is too large to copy, the sketch stays and the caption says why");
  await send(true);
  const painted = document.querySelector(".bar-mirror__paint")?.shadowRoot?.querySelector<HTMLElement>(".island");
  check(document.querySelector(".island-bar-preview[data-mirror='bar'][data-live]") && !document.querySelector(".island-bar-preview__bar") && painted
    && getComputedStyle(painted).backgroundColor === "rgb(12, 34, 56)" && Math.round(painted.getBoundingClientRect().width) === 300,
    "Once the island sends its bar, the preview paints that instead of the sketch, at the island's own size and colours");
  check(!painted?.hasAttribute("onclick") && !painted?.querySelector("script") && !(window as unknown as { mirrorRan?: boolean }).mirrorRan,
    "Scripts and handlers in what the island sent are stripped");
  const mail = hit("mail");
  check(mail?.closest("[data-lane]")?.getAttribute("data-lane") === "right" && hit("status-light")?.closest("[data-lane]")?.getAttribute("data-lane") === "left"
    && !hit("not-listed") && Math.round(mail!.getBoundingClientRect().width) === 22,
    "Each item the island reports gets a target over it, on the side of the summary it sits on; things that are not bar items get none");
  const seen = (item: string) => [chip(item)?.getAttribute("data-seen") ?? null, chip(item)?.querySelector(".lane-chip__seen")?.textContent ?? null].join(":");
  check(seen("timer") === "empty:暂无内容" && seen("music") === "empty:暂无内容" && seen("mail") === ":" && seen("status-light") === ":"
    && chip("timer")?.getAttribute("aria-label")?.endsWith("暂无内容"),
    `Chips of items that are on the bar but draw nothing on the island right now are dimmed and say so (${seen("timer")}, ${seen("mail")})`);
  check(seen("update") === "left:在左侧" && chip("update")?.getAttribute("title")?.includes("刘海左边"),
    "A right-lane item the island shows left of the summary is marked as shown on the left");
  await act(async () => { mail!.click(); });
  check(mail?.getAttribute("aria-pressed") === "true" && chip("mail")?.classList.contains("lane-chip--found"), "Clicking an item in the mirror finds its chip below");
  mail!.scrollIntoView({ block: "center" });
  const from = middle(mail!);
  const to = middle(document.querySelector(".bar-mirror__zone[data-lane='left']")!);
  await act(async () => { pointer("pointerdown", mail!, from.x, from.y); pointer("pointermove", window, to.x, to.y); });
  check(document.querySelector(".bar-mirror__zone[data-lane='left'][data-over]") && document.querySelector(".bar-mirror__drop") && lane("left").includes("新邮件提醒") && saved() === null,
    "Dragging it over the left of the mirror marks where it will land and previews it in the lanes, without saving");
  await act(async () => { pointer("pointerup", window, to.x, to.y); });
  check(savedItem("mail")?.zone === "left" && !document.querySelector(".bar-mirror__drop"), "Letting go saves it on the left");
  await send(false);
  check(document.querySelector(".island-bar-preview[data-mirror]:not([data-live])") && document.querySelector(".island-bar-preview__caption")?.textContent === "岛现在展开着，或者藏到屏幕边上了，这是它上一次收起时的样子"
    && document.querySelector(".bar-mirror__paint")?.shadowRoot?.querySelector(".island"),
    "While the island is open the last bar stays, dimmed, with a note");
  check(!document.querySelector(".lane-chip[data-seen]"), "A stale frame marks no chips as empty or moved");
  await reset();
}

export async function checkCollapsedLanes(check: Check) {
  localStorage.removeItem("fuyu-collapsed-items");
  check(lane("left") === "浮屿水母" && lane("center") === "中心图案" && lane("right").startsWith("新邮件提醒") && lane("right").endsWith("会话数 / 会话环|大写锁定|计时器") && off() === "时钟|未读消息|电池|外设电量" && saved() === null,
    "The lanes show the default layout without saving anything, and clock, unread messages, battery and peripheral battery, off by default, wait in the list below");
  await checkKeyboard(check);
  await checkButtons(check);
  await checkDrag(check);
  await checkNotch(check);
  await overflow(["session-count", "timer"]);
  check(document.querySelector(".collapsed-lanes__lane[data-lane='right'] .collapsed-lanes__fold + .lane-chip")?.getAttribute("data-item") === "session-count"
    && chip("timer")?.hasAttribute("data-spilled") && more() === "+2", "Items the island had no room for are marked after a fold line and counted in the preview's +N");
  await overflow(null);
  check(!document.querySelector(".collapsed-lanes__fold") && !more(), "The fold line goes away when the island has room again");
  await act(async () => { await (await import("@tauri-apps/api/event")).emit("plugin-bar-usage-report", { id: 1, collapsed: false, barWidth: null, items: [{ id: "weather", owner: "@fuyu/weather", hideable: true, box: null, name: "天气" }, { id: "ring", owner: "@fuyu/todo-ring", hideable: false, box: null, name: "待办环" }] }); await new Promise((resolve) => setTimeout(resolve, 50)); });
  await act(async () => { chip("weather")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 40, clientY: 40 })); });
  await act(async () => { document.querySelector<HTMLButtonElement>(".lane-menu [data-place='left']")!.click(); });
  check(lane("left") === "浮屿水母|天气" && !lane("right").includes("待办环") && savedItem("weather")?.zone === "left", "A plugin item the island reports is listed by name and can change sides; one that cannot be hidden is left out");
  await checkMirror(check);
  localStorage.removeItem("fuyu-collapsed-items");
}
