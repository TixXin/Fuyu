import { act } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { DESKTOP_WIDGETS_FRAME_EVENT } from "../../../src/desktop/ui/features/desktop-widgets/api";
import type { DesktopWidgetItem } from "../../../src/desktop/ui/features/desktop-widgets/types";
import type { Wallpapers } from "../../../src/desktop/ui/lib/settings/api";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { useDesktopWallpapers } from "../../../src/desktop/ui/windows/desktop-widgets/useDesktopWallpapers";
import { until } from "../shared/pollUntil";

export const desktopWallpapers: { value: Wallpapers | null } = { value: null };

type Tools = {
  check: (condition: unknown, label: string) => void;
  card: (id: string) => HTMLElement | null;
  solidContrast: (node: HTMLElement) => number;
  showCards: (cards: DesktopWidgetItem[]) => Promise<void>;
  writeSettings: (value: string) => Promise<void>;
};

const GLASS: DesktopWidgetItem = {
  id: "todos", size: "m", x: 368, y: 224, appearance: { preset: "ios-glass", material: "liquid-glass", opacity: 26, blur: 20 },
};
const SOLID: DesktopWidgetItem = {
  id: "todos", size: "m", x: 32, y: 32, appearance: { preset: "ios-solid", material: "solid", opacity: 100 },
};

const layer = (node: HTMLElement | null, name: string) =>
  node?.querySelector<HTMLElement>(`.desktop-widget-backdrop__${name}`) ?? null;

const flatImage = (color: string) => `data:image/svg+xml,${encodeURIComponent(
  `<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="720"><rect width="1280" height="720" fill="${color}"/></svg>`,
)}`;

async function changeWallpapers(next: Wallpapers | null) {
  desktopWallpapers.value = next;
  await act(async () => { await emit("wallpaper-changed"); });
}

async function checkReducedTransparency({ check, card, showCards }: Tools) {
  await showCards([GLASS]);
  await until(() => layer(card("todos"), "wallpaper"));
  const rules = [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules])
    .filter((rule): rule is CSSMediaRule => rule instanceof CSSMediaRule && rule.conditionText.includes("prefers-reduced-transparency"));
  const conditions = rules.map((rule) => rule.media.mediaText);
  for (const rule of rules) rule.media.mediaText = "all";
  const hidden = ["wallpaper", "rim"].every((name) => {
    const node = layer(card("todos"), name);
    return node && getComputedStyle(node).display === "none";
  });
  const fill = getComputedStyle(layer(card("todos"), "glass-tint")!).backgroundColor;
  rules.forEach((rule, index) => { rule.media.mediaText = conditions[index]; });
  check(hidden && fill === "rgb(3, 3, 3)", "系统关掉透明效果时，iOS 玻璃退回不透明的底");
}

async function checkMidToneBase({ check, card, solidContrast, showCards, writeSettings }: Tools) {
  await showCards([SOLID]);
  const settings = { ...DEFAULT_SETTINGS, islandMotion: "none", themeMode: "dark" };
  await writeSettings(JSON.stringify(settings));
  const fill = () => getComputedStyle(card("todos")!).backgroundColor;
  const lifted = fill();
  const contrasts: number[] = [];
  for (const darkBackgroundColor of ["#686868", "#707070"]) {
    const before = fill();
    await writeSettings(JSON.stringify({ ...settings, darkBackgroundColor }));
    await until(() => fill() !== before);
    contrasts.push(solidContrast(card("todos")!));
  }
  await writeSettings(JSON.stringify(settings));
  await until(() => fill() === lifted);
  check(contrasts.every((value) => value >= 4.5), "自定义成中等深度的底色时，iOS 实底的文字对比度不低于 4.5:1");
  check(lifted === "color(srgb 0.120471 0.120471 0.120471)", "默认底色的 iOS 实底还是原来的深灰");
}

async function checkWallpaperCache({ check }: Tools) {
  const original = desktopWallpapers.value!;
  let cached: string[] = [];
  function Probe({ needed }: { needed: boolean }) {
    cached = [...useDesktopWallpapers(needed).sizes.keys()];
    return null;
  }
  const root = createRoot(document.createElement("div"));
  await act(async () => { root.render(<Probe needed />); });
  const slides = ["#203040", "#405060", "#607080"].map(flatImage);
  for (const image of slides) {
    await changeWallpapers({ ...original, monitors: original.monitors.map((monitor) => ({ ...monitor, image })) });
    await until(() => cached.includes(image));
  }
  check(cached.length === 1 && cached[0] === slides[2], "壁纸轮播换过以后，只留正在用的那张");
  await act(async () => { root.render(<Probe needed={false} />); });
  check(cached.length === 0, "没有玻璃卡片时不留壁纸缓存");
  await act(async () => { root.unmount(); });
  await changeWallpapers(original);
}

async function checkSlideshow({ check, card, showCards }: Tools) {
  const original = desktopWallpapers.value!;
  const slide = (image: string) => ({ ...original, monitors: original.monitors.map((monitor) => ({ ...monitor, image })) });
  const drawn = () => layer(card("todos"), "wallpaper")?.style.backgroundImage ?? "";
  const [first, second] = ["#101820", "#182028"].map(flatImage);
  await showCards([GLASS]);
  await changeWallpapers(slide(first));
  await until(() => drawn().includes(first) && !layer(card("todos"), "guard"));
  const RealImage = window.Image;
  let decoded = 0;
  window.Image = class extends RealImage {
    constructor(width?: number, height?: number) {
      super(width, height);
      decoded += 1;
    }
  };
  const gaps: string[] = [];
  const observer = new MutationObserver(() => {
    if (!drawn()) gaps.push("wallpaper");
    if (layer(card("todos"), "guard")) gaps.push("guard");
  });
  observer.observe(card("todos")!, { childList: true, subtree: true, attributes: true });
  await changeWallpapers(slide(second));
  await until(() => drawn().includes(second));
  observer.disconnect();
  window.Image = RealImage;
  check(gaps.length === 0, "壁纸轮播换图时，新图读好之前玻璃里一直是上一张");
  check(decoded === 1, "换一次壁纸只读一遍新图");
  await changeWallpapers(original);
  await until(() => drawn().includes(original.monitors[0].image!));
}

async function checkScaledDesktop({ check, card, showCards }: Tools) {
  const original = desktopWallpapers.value!;
  const frame = { x: 0, y: 0, width: 1280, height: 680, workWidth: 1280, workHeight: 680, workX: 0, workY: 40 };
  const home = { width: window.innerWidth, height: window.innerHeight };
  const drawn = () => layer(card("todos"), "wallpaper")?.style;
  await showCards([GLASS]);
  Object.defineProperty(window, "devicePixelRatio", { configurable: true, value: 1.5 });
  await act(async () => { await emit(DESKTOP_WIDGETS_FRAME_EVENT, frame); });
  await changeWallpapers({ ...original, monitors: [{ ...original.monitors[0], width: 1920, height: 1080 }] });
  await until(() => drawn()?.backgroundSize === "1280px 720px");
  check(
    drawn()?.backgroundSize === "1280px 720px" && drawn()?.backgroundPosition === "-344px -240px",
    "缩放 150%、任务栏在上方时，玻璃里的壁纸和桌面对齐",
  );
  Reflect.deleteProperty(window, "devicePixelRatio");
  await act(async () => { await emit(DESKTOP_WIDGETS_FRAME_EVENT, { ...home, x: 0, y: 0, workWidth: home.width, workHeight: home.height }); });
  await changeWallpapers(original);
}

export async function runGlassChecks(tools: Tools) {
  await checkReducedTransparency(tools);
  await checkMidToneBase(tools);
  await checkWallpaperCache(tools);
  await checkSlideshow(tools);
  await checkScaledDesktop(tools);
}
