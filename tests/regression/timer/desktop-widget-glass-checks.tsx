import type { DesktopWidgetItem } from "../../../src/desktop/ui/features/desktop-widgets/types";
import type { Wallpapers } from "../../../src/desktop/ui/lib/settings/api";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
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

export async function runGlassChecks(tools: Tools) {
  await checkReducedTransparency(tools);
  await checkMidToneBase(tools);
}
