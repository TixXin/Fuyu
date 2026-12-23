import { act } from "react";
import { until } from "../shared/pollUntil";
import { SAMPLE_QR } from "./onboardingFetch";

const LIST = {
  version: 1,
  groups: [
    { id: "wechat-users", platform: "wechat", name: { "zh-CN": "浮屿用户交流群", en: "Fuyu users" }, qr: "wechat-group.png", expiresAt: "2099-12-31" },
    { id: "qq-users", platform: "qq", name: { "zh-CN": "Fuyu-浮屿交流群", en: "Fuyu QQ group" }, qr: "qq-group.png", number: "610594458", link: "https://qm.qq.com/q/sample" },
    { id: "old-group", platform: "wechat", name: { "zh-CN": "过期的群", en: "Old group" }, qr: "old-group.png", expiresAt: "2000-01-01" },
  ],
};

const HOSTS = ["raw.githubusercontent.com", "api.github.com", "fuyu.tix.xin"];
const isCommunityAsset = (url: string) => /\/(docs\/assets|lists)\/community\//.test(url);

function stubCommunity(firstReachable = 0) {
  const originalFetch = window.fetch;
  const originalSetAttribute = Element.prototype.setAttribute;
  const originalSrc = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, "src")!;
  const clipboard = navigator.clipboard;
  const originalWrite = clipboard.write;
  const written: ClipboardItem[] = [];
  const asked: string[] = [];
  window.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    if (isCommunityAsset(url)) asked.push(url);
    if (isCommunityAsset(url) && HOSTS.indexOf(new URL(url).hostname) < firstReachable) throw new TypeError("offline");
    if (/community\.json(\?|$)/.test(url)) return new Response(JSON.stringify(LIST), { status: 200 });
    if (isCommunityAsset(url)) return originalFetch(SAMPLE_QR);
    return originalFetch(input, init);
  }) as typeof window.fetch;
  Element.prototype.setAttribute = function (name: string, value: string) {
    const swapped = this instanceof HTMLImageElement && name === "src" && isCommunityAsset(value) ? SAMPLE_QR : value;
    originalSetAttribute.call(this, name, swapped);
  };
  Object.defineProperty(HTMLImageElement.prototype, "src", {
    ...originalSrc,
    set(this: HTMLImageElement, value: string) { originalSrc.set!.call(this, isCommunityAsset(value) ? SAMPLE_QR : value); },
  });
  clipboard.write = async (items: ClipboardItems) => { written.push(...items); };
  const restore = () => {
    window.fetch = originalFetch;
    Element.prototype.setAttribute = originalSetAttribute;
    Object.defineProperty(HTMLImageElement.prototype, "src", originalSrc);
    clipboard.write = originalWrite;
  };
  return { written, asked, restore };
}

const COPY_KEY = "fuyu-community-copy";
const keptImages = () => Object.keys((JSON.parse(localStorage.getItem(COPY_KEY) ?? "{}") as { images?: object }).images ?? {}).length;

const viewer = () => document.querySelector<HTMLElement>("[data-community-viewer]");
const zoom = (id: string) => document.querySelector<HTMLButtonElement>(`[data-community-qr='${id}']`);
const press = (key: string) => act(async () => { viewer()!.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })); });

const settingRow = (title: string) => [...document.querySelectorAll<HTMLElement>(".settings-row")].find((row) => row.querySelector(".settings-row__title")?.textContent === title);

export async function checkAboutHelp(check: (condition: unknown, message: string) => void) {
  const tipsSwitch = () => settingRow("在岛上显示小贴士")?.querySelector<HTMLInputElement>("input");
  const tipsOff = () => (JSON.parse(localStorage.getItem("fuyu-first-hints") ?? "{}") as { off?: boolean }).off === true;
  check(tipsSwitch()?.checked === true && !tipsOff(), "Help has the island tips switch, on by default");
  await act(async () => { tipsSwitch()!.click(); }); check(tipsSwitch()?.checked === false && tipsOff(), "Turning island tips off saves it where the island reads it");
  await act(async () => { tipsSwitch()!.click(); }); check(tipsSwitch()?.checked === true && !tipsOff(), "Turning them back on clears it");
  await checkCommunity(check);
}

async function openHelpAgain() {
  await act(async () => { document.querySelector<HTMLElement>(".settings-tabs__tab[data-tab='aboutChangelog']")!.click(); });
  await act(async () => { document.querySelector<HTMLElement>(".settings-tabs__tab[data-tab='aboutHelp']")!.click(); });
}

async function checkCommunity(check: (condition: unknown, message: string) => void) {
  const stub = stubCommunity();
  try {
    await openHelpAgain();
    await until(() => zoom("wechat-users") && zoom("qq-users"));
    const grid = document.querySelector<HTMLElement>(".community-grid")!;
    const boxes = () => [...grid.querySelectorAll<HTMLElement>(".community-card")].map((card) => card.getBoundingClientRect());
    grid.style.width = "760px";
    const [wide1, wide2] = boxes();
    check(Math.abs(wide1.top - wide2.top) < 1 && wide2.left > wide1.right, "Community groups sit in two columns when there is room");
    grid.style.width = "400px";
    const [narrow1, narrow2] = boxes();
    check(narrow2.top >= narrow1.bottom && Math.abs(narrow2.left - narrow1.left) < 1, "…and stack into one column in a narrow window");
    grid.style.width = "";
    const expired = document.querySelector("[data-community='old-group']");
    check(expired?.textContent?.includes("已过期") && !zoom("old-group"), "An expired QR code says so and cannot be enlarged");

    await act(async () => { zoom("wechat-users")!.click(); });
    check(viewer()?.dataset.communityViewer === "wechat-users" && viewer()!.getAttribute("aria-modal") === "true" && document.activeElement?.getAttribute("aria-label") === "关闭", "Clicking a QR code opens it enlarged, with focus on Close");
    check(viewer()!.querySelector(".community-viewer__position")?.textContent === "1 / 2", "The enlarged view counts only the groups that have a usable QR code");
    await press("ArrowRight");
    check(viewer()?.dataset.communityViewer === "qq-users", "The right arrow moves to the next group");
    await press("ArrowRight");
    check(viewer()?.dataset.communityViewer === "qq-users", "…and stops at the last one");
    await act(async () => { viewer()!.querySelector<HTMLButtonElement>("[data-community-copy-image]")!.click(); });
    await until(() => stub.written.length === 1);
    const pngType = stub.written[0]?.types.includes("image/png");
    const png = pngType ? await stub.written[0].getType("image/png") : null;
    check(png && png.type === "image/png" && png.size > 0 && viewer()!.textContent?.includes("已复制图片"), "Copy image puts the QR code on the clipboard as a PNG");
    await press("Escape");
    check(!viewer() && document.activeElement === zoom("qq-users"), "Esc closes the enlarged view and returns focus to the QR code last shown");
    await act(async () => { zoom("wechat-users")!.click(); });
    const backdrop = document.querySelector<HTMLElement>(".community-viewer")!;
    const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
    await act(async () => { backdrop.dispatchEvent(down); });
    check(!viewer() && down.defaultPrevented && document.activeElement === zoom("wechat-users"), "Clicking outside the enlarged card closes it and the click does not take the focus from the QR code");
  } finally {
    stub.restore();
  }
  await checkCommunityFallback(check);
}

async function checkCommunityFromSite(check: (condition: unknown, message: string) => void) {
  const stub = stubCommunity(2);
  const image = () => zoom("wechat-users")?.querySelector<HTMLImageElement>("img");
  const card = () => document.querySelector<HTMLElement>("[data-community='wechat-users']");
  try {
    await openHelpAgain();
    await until(() => image()?.src.startsWith("data:") && image()!.naturalWidth);
    const asked = [...stub.asked];
    check([...new Set(asked.map((url) => new URL(url).hostname))].join() === HOSTS.join() && image()?.naturalWidth, "With both GitHub addresses unreachable the groups and their QR codes come from our website");
    await act(async () => { image()!.dispatchEvent(new Event("error")); });
    await until(() => card()?.textContent?.includes("二维码上次更新于"));
    check(image()?.src.startsWith("data:") && card()?.textContent?.includes("二维码上次更新于"), "A QR code the website could not give falls back to the last one read, with its time");
    await act(async () => { image()!.dispatchEvent(new Event("error")); });
    const reload = card()?.querySelector<HTMLButtonElement>(".community-card__failed button");
    check(reload && stub.asked.slice(asked.length).every((url) => new URL(url).hostname === HOSTS[2]), "When that one cannot be shown either it offers Reload, and nothing is looked for on GitHub");
    await act(async () => { reload!.click(); });
    await until(() => image()?.naturalWidth);
    check(image()?.naturalWidth, "Reload asks the website again");
  } finally {
    stub.restore();
  }
}

async function checkCommunityOffline(check: (condition: unknown, message: string) => void) {
  await until(() => keptImages() === 2);
  check(keptImages() === 2, "The list and its usable QR codes are kept on this computer");
  const kept = localStorage.getItem(COPY_KEY)!;
  const stub = stubCommunity(HOSTS.length);
  const help = () => document.querySelector<HTMLElement>(".community-saved");
  try {
    await openHelpAgain();
    await until(() => help() && zoom("wechat-users")?.querySelector("img")?.naturalWidth);
    check(help()?.textContent?.includes("上次更新于") && zoom("wechat-users") && zoom("qq-users"), "With nothing reachable the last list shows, with the time it was read");
    check(document.querySelector("[data-community='old-group']")?.textContent?.includes("已过期") && !zoom("old-group"), "…and an expired QR code in it stays hidden");
    check(stub.asked.every((url) => HOSTS.includes(new URL(url).hostname)), "…and no mirror was asked");
    localStorage.removeItem(COPY_KEY);
    await act(async () => { help()!.querySelector("button")!.click(); });
    await until(() => settingRow("读不到群列表，可能是网络不通。"));
    check(settingRow("读不到群列表，可能是网络不通。") && !help(), "Without a kept list the page says it could not be read");
  } finally {
    localStorage.setItem(COPY_KEY, kept);
    stub.restore();
  }
}

async function checkCommunityFallback(check: (condition: unknown, message: string) => void) {
  const stub = stubCommunity(1);
  const image = () => zoom("wechat-users")?.querySelector<HTMLImageElement>("img");
  try {
    await openHelpAgain();
    await until(() => image()?.src.startsWith("blob:") && image()!.naturalWidth > 0);
    check(image()?.src.startsWith("blob:") && image()!.naturalWidth > 0, "With the raw address unreachable the QR codes load through GitHub's API");
    check(stub.asked.length > 2 && stub.asked.every((url) => /^https:\/\/(raw\.githubusercontent|api\.github)\.com\//.test(url)), "…and nothing is asked of a mirror");
    await act(async () => { zoom("wechat-users")!.click(); });
    await act(async () => { viewer()!.querySelector<HTMLButtonElement>("[data-community-copy-image]")!.click(); });
    await until(() => stub.written.length === 1);
    const png = await stub.written[0].getType("image/png");
    check(png.type === "image/png" && png.size > 0, "A QR code loaded that way can be copied too");
    await press("Escape");
  } finally {
    stub.restore();
  }
  await checkCommunityFromSite(check);
  await checkCommunityOffline(check);
  const again = stubCommunity();
  try {
    await openHelpAgain();
    await until(() => zoom("wechat-users") && zoom("qq-users"));
  } finally {
    again.restore();
  }
}
