import { act } from "react";
import { dismissIslandOverlays } from "../../../src/desktop/ui/lib/island-overlay/dismissOverlays";
import { until } from "../shared/pollUntil";

type Context = {
  root: HTMLElement;
  check: (condition: unknown, label: string) => void;
  pressAt: (x: number, y: number) => Promise<Element>;
  centerSpot: (element: Element) => { x: number; y: number };
  getCollapses: () => number;
};

function parseRgb(color: string) {
  const match = color.match(/^rgba?\(([^)]+)\)/);
  if (!match) return null;
  const parts = match[1].split(/[ ,/]+/).filter(Boolean).map(Number);
  return { r: parts[0], g: parts[1], b: parts[2], a: parts.length > 3 ? parts[3] : 1 };
}

function luminance(rgb: { r: number; g: number; b: number }) {
  const channel = (v: number) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(rgb.r) + 0.7152 * channel(rgb.g) + 0.0722 * channel(rgb.b);
}

function contrastRatio(fgColor: string, bgColor: string) {
  const fg = parseRgb(fgColor);
  const bg = parseRgb(bgColor);
  if (!fg || !bg) return 0;
  const alpha = fg.a;
  const mixed = {
    r: fg.r * alpha + bg.r * (1 - alpha),
    g: fg.g * alpha + bg.g * (1 - alpha),
    b: fg.b * alpha + bg.b * (1 - alpha),
  };
  const [hi, lo] = [luminance(mixed), luminance(bg)].sort((a, b) => b - a);
  return (hi + 0.05) / (lo + 0.05);
}

function labelFits(button: HTMLButtonElement) {
  const span = button.querySelector<HTMLElement>(".translation-lang-trigger__label");
  return Boolean(span && span.scrollWidth <= span.clientWidth + 0.5);
}

export async function runTranslationMenuChecks({ root, check, pressAt, centerSpot, getCollapses }: Context) {
  const find = <T extends Element = HTMLElement>(selector: string) => root.querySelector<T>(selector);
  const findAll = <T extends Element = HTMLElement>(selector: string) => [...root.querySelectorAll<T>(selector)];

  check(findAll(".translation-panel select").length === 0, "翻译页语言选择不使用原生 select");

  const getTriggers = () => findAll<HTMLButtonElement>(".translation-panel__lang");
  const [sourceBtn, targetBtn] = getTriggers();
  check(Boolean(sourceBtn && targetBtn), "翻译页渲染源语言和目标语言弹出按钮");
  check(
    sourceBtn.getAttribute("aria-haspopup") === "menu"
      && targetBtn.getAttribute("aria-haspopup") === "menu"
      && Boolean(sourceBtn.dataset.tooltip)
      && Boolean(targetBtn.dataset.tooltip),
    "翻译语言按钮带 menu 语义与完整提示属性",
  );
  check(labelFits(sourceBtn) && labelFits(targetBtn), "默认语言胶囊「自动」「自动（中英）」完整显示不截断");

  const openMenu = async (trigger: HTMLButtonElement) => {
    const spot = centerSpot(trigger);
    await pressAt(spot.x, spot.y);
    check(await until(() => Boolean(document.querySelector(".row-menu[role='menu']"))), "点击语言胶囊展开岛内语言列表");
    return document.querySelector<HTMLElement>(".row-menu[role='menu']")!;
  };

  const menu = await openMenu(targetBtn);
  const surfaceBox = find(".island__surface")!.getBoundingClientRect();
  const triggerBox = targetBtn.getBoundingClientRect();
  const menuBox = menu.getBoundingClientRect();
  check(
    menuBox.width > 0
      && menuBox.height > 0
      && menuBox.left >= surfaceBox.left - 0.5
      && menuBox.right <= surfaceBox.right + 0.5
      && menuBox.top >= triggerBox.bottom - 0.5
      && menuBox.bottom <= surfaceBox.bottom + 0.5,
    "语言列表紧贴胶囊下方且完整落在岛面板范围内",
  );

  const items = [...menu.querySelectorAll<HTMLButtonElement>("[role='menuitemradio']")];
  check(items.length === 15, `目标语言列表含 15 个选项（实际 ${items.length}）`);
  const checkedItem = items.find((item) => item.getAttribute("aria-checked") === "true");
  check(
    checkedItem?.dataset.menuItem === "auto" && Boolean(checkedItem.querySelector(".row-menu__check svg")),
    "当前语言项带 aria-checked 与勾选图标",
  );
  check(menu.scrollHeight > menu.clientHeight, "14 种语言在限高列表中可纵向滚动");
  menu.scrollTop = menu.scrollHeight;
  const lastItem = items[items.length - 1];
  const lastBox = lastItem.getBoundingClientRect();
  check(
    lastItem.dataset.menuItem === "ar"
      && lastBox.top >= menuBox.top - 0.5
      && lastBox.bottom <= menuBox.bottom + 0.5,
    "滚动列表可到达并选中最后一项「阿拉伯语」",
  );

  const darkBg = getComputedStyle(menu).backgroundColor;
  const darkFg = getComputedStyle(items[1]).color;
  const darkRatio = contrastRatio(darkFg, darkBg);
  check(darkRatio >= 4.5, `深色岛语言列表文字对比度达标（${darkRatio.toFixed(2)}）`);

  const collapsesBeforeBlank = getCollapses();
  const panelBox = find("#island-panel")!.getBoundingClientRect();
  await pressAt(Math.round(panelBox.right - 16), Math.round(panelBox.bottom - 16));
  check(!document.querySelector(".row-menu[role='menu']") && getCollapses() === collapsesBeforeBlank, "语言列表打开时点面板空白只关闭列表、不收起岛");

  await act(async () => {
    targetBtn.focus();
    targetBtn.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }));
  });
  check(await until(() => Boolean(document.querySelector(".row-menu[role='menu']"))), "按方向下键打开语言列表");
  const kbMenu = document.querySelector<HTMLElement>(".row-menu[role='menu']")!;
  check(await until(() => document.activeElement?.getAttribute("data-menu-item") === "auto"), "键盘打开列表自动聚焦当前项");
  await act(async () => {
    document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true, cancelable: true }));
  });
  check(document.activeElement?.getAttribute("data-menu-item") === "ar", "按 End 键跳到最后一项「阿拉伯语」");
  const collapsesBeforeEsc = getCollapses();
  await act(async () => {
    document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  });
  check(
    !document.querySelector(".row-menu[role='menu']")
      && document.activeElement === targetBtn
      && getCollapses() === collapsesBeforeEsc,
    "按 Esc 关闭语言列表、焦点回胶囊且不收起岛",
  );
  void kbMenu;

  const pickMenu = await openMenu(targetBtn);
  pickMenu.scrollTop = pickMenu.scrollHeight;
  const arabicItem = pickMenu.querySelector<HTMLButtonElement>("[data-menu-item='ar']")!;
  await act(async () => { arabicItem.click(); });
  check(!document.querySelector(".row-menu[role='menu']"), "点选语言后列表立即关闭");
  check(
    targetBtn.textContent?.includes("阿拉伯语") === true && labelFits(targetBtn),
    "选完后目标语言胶囊更新为「阿拉伯语」且完整显示",
  );

  const stage = find<HTMLElement>(".stage")!;
  stage.classList.add("island-light");
  stage.style.setProperty("--island-ink-rgb", "24, 24, 30");
  stage.style.setProperty("--island-background-color", "#f2f2f5");
  const lightMenu = await openMenu(targetBtn);
  const lightChecked = lightMenu.querySelector<HTMLButtonElement>("[data-menu-item='ar']")!;
  const lightBg = getComputedStyle(lightMenu).backgroundColor;
  const lightFg = getComputedStyle(lightChecked).color;
  const lightRatio = contrastRatio(lightFg, lightBg);
  check(
    lightChecked.getAttribute("aria-checked") === "true" && lightRatio >= 4.5,
    `浅色岛语言列表当前项标记清晰且对比度达标（${lightRatio.toFixed(2)}）`,
  );
  await act(async () => { dismissIslandOverlays(); });
  check(!document.querySelector(".row-menu[role='menu']"), "岛收起广播同步关闭翻译语言列表");
  stage.classList.remove("island-light");
  stage.style.removeProperty("--island-ink-rgb");
  stage.style.removeProperty("--island-background-color");

  const panelEl = find<HTMLElement>(".translation-panel")!;
  const prevWidth = panelEl.style.width;
  const prevHeight = panelEl.style.height;
  panelEl.style.width = "320px";
  panelEl.style.height = "190px";
  const barBox = find(".translation-panel__bar")!.getBoundingClientRect();
  const langsBox = find(".translation-panel__languages")!.getBoundingClientRect();
  const providerBox = find(".translation-panel__provider")!.getBoundingClientRect();
  const swapBox = find(".translation-panel__swap")!.getBoundingClientRect();
  const narrowSrcBox = sourceBtn.getBoundingClientRect();
  const narrowDstBox = targetBtn.getBoundingClientRect();
  check(
    langsBox.left >= barBox.left - 0.5
      && narrowSrcBox.right <= swapBox.left + 0.5
      && swapBox.right <= narrowDstBox.left + 0.5
      && langsBox.right <= providerBox.left + 0.5
      && providerBox.right <= barBox.right + 0.5
      && labelFits(targetBtn),
    "320px 窄面板下语言胶囊与服务商按钮不溢出、不重叠且中文语言名完整",
  );
  panelEl.style.width = prevWidth;
  panelEl.style.height = prevHeight;

  const resetMenu = await openMenu(targetBtn);
  const autoItem = resetMenu.querySelector<HTMLButtonElement>("[data-menu-item='auto']")!;
  await act(async () => { autoItem.click(); });
  check(targetBtn.textContent?.includes("自动") === true, "恢复默认翻译方向以保持快照稳定");
}
