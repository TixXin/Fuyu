import { act } from "react";
import { setResizeEditing, getResizeState } from "../../../src/desktop/ui/windows/island/resize/session";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";
import { animationsDone, until } from "../shared/pollUntil";

export type ReportedRect = { x: number; y: number; width: number; height: number } | null;

type ChipsChecks = {
  check: (condition: unknown, label: string) => void;
  reported: () => ReportedRect;
  settings: () => IslandSettings;
  applySettings: (next: IslandSettings) => void;
};

const USUAL_STAGE = 820;
const GAP = 24;

export async function runChipsChecks({ check, reported, settings, applySettings }: ChipsChecks) {
  const html = document.documentElement;
  const fixture = document.getElementById("fixture")!;
  const row = () => document.querySelector(".island-resize__chips")!.getBoundingClientRect();
  const island = () => document.querySelector(".island")!.getBoundingClientRect();
  const buttons = () => [...document.querySelectorAll<HTMLButtonElement>(".island-resize__chips button")];
  const clickable = (button: HTMLButtonElement) => {
    const rect = reported();
    const box = button.getBoundingClientRect();
    return rect !== null && box.left >= rect.x - 0.5 && box.right <= rect.x + rect.width + 0.5 && box.top >= rect.y - 0.5 && box.bottom <= rect.y + rect.height + 0.5;
  };
  const dead = () => buttons().filter((button) => !clickable(button)).map((button) => button.textContent).join("、") || "无";
  const settled = () => until(() => animationsDone(document.querySelector(".island")!) && buttons().every(clickable), 3000);
  const pick = async (name: string) => {
    const button = buttons().find((entry) => entry.textContent === name)!;
    check(clickable(button), `「${name}」在原生侧登记的可点区域里`);
    await act(async () => button.click());
  };
  const stage = (width: number) => act(async () => {
    fixture.style.width = `${width}px`;
    window.dispatchEvent(new Event("resize"));
  });
  const align = (values: Record<string, string>) => act(async () => {
    for (const [name, value] of Object.entries(values)) html.style.setProperty(name, value);
  });
  const press = (key: string, shiftKey = false) => act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key, shiftKey })); });
  const edit = () => act(async () => setResizeEditing(true));
  const widest = 1920 - GAP + 4 + 8;

  const original = settings();
  await act(async () => applySettings({ ...original, collapsedWidthExtra: 0 }));
  await stage(USUAL_STAGE);
  await edit();
  await settled();
  const badge = document.querySelector(".island-resize__badge")!.getBoundingClientRect();
  check(badge.height >= 18 && badge.top >= island().bottom && badge.bottom <= row().top, `调整时宽度标签整个露在岛和按钮排之间（高 ${Math.round(badge.height)}）`);
  await pick("最大");
  await stage(widest);
  await settled();
  check(buttons().every(clickable), `选「最大」撑宽窗口后，下面那排按钮都还点得到（点不到的：${dead()}）`);
  await pick("+60");
  await stage(USUAL_STAGE);
  await settled();
  check(settings().collapsedWidthExtra === 60 && buttons().every(clickable), `从「最大」换回「+60」、窗口收窄后按钮都点得到（点不到的：${dead()}）`);
  await pick("最大");
  await stage(widest);
  await settled();
  await press("Escape");
  check(!getResizeState().editing && settings().collapsedWidthExtra === 0 && reported() === null, "选「最大」后按 Esc 退出、宽度还原、可点区域收回");
  await stage(USUAL_STAGE);
  await edit();
  await settled();
  await pick("最大");
  await stage(widest);
  await settled();
  await pick("完成");
  check(!getResizeState().editing && settings().collapsedWidthExtra > 1000 && reported() === null, "选「最大」后点「完成」退出、宽度留下、可点区域收回");

  await act(async () => applySettings({ ...original, collapsedWidthExtra: -60 }));
  await stage(USUAL_STAGE);
  for (const [side, offset] of [["左", -270], ["右", 270]] as const) {
    await align({ "--island-anchor-offset-x": `${offset}px`, "--island-work-left": "0px", "--island-work-right": `${USUAL_STAGE}px` });
    await edit();
    await settled();
    check(row().left >= -0.5 && row().right <= USUAL_STAGE + 0.5 && buttons().every(clickable), `窄岛靠屏幕${side}边时按钮排整排留在屏幕里（${Math.round(row().left)}–${Math.round(row().right)}，点不到的：${dead()}）`);
    await press("Escape");
  }
  for (const name of ["--island-anchor-offset-x", "--island-work-left", "--island-work-right"]) html.style.removeProperty(name);

  const edge = html.dataset.islandEdge;
  html.dataset.islandEdge = "bottom";
  await edit();
  await settled();
  check(row().bottom <= island().top && buttons().every(clickable), `岛贴屏幕底边时按钮排在岛上面（按钮排底 ${Math.round(row().bottom)}，岛顶 ${Math.round(island().top)}）`);
  await press("Escape");
  if (edge === undefined) delete html.dataset.islandEdge;
  else html.dataset.islandEdge = edge;

  await align({ "--island-anchor-offset-y": "300px", "--island-work-top": "0px", "--island-work-bottom": "380px" });
  await edit();
  await settled();
  check(row().bottom <= island().top && buttons().every(clickable), `岛浮在屏幕底部附近、下面放不下时按钮排换到上面（按钮排底 ${Math.round(row().bottom)}，岛顶 ${Math.round(island().top)}）`);
  await press("Escape");
  for (const name of ["--island-anchor-offset-y", "--island-work-top", "--island-work-bottom"]) html.style.removeProperty(name);

  for (const [mode, key] of [["fixed", "collapsedFixedWidth"], ["strip", "collapsedStripPercent"]] as const) {
    await act(async () => applySettings({ ...original, collapsedWidthMode: mode }));
    await edit();
    await press("ArrowLeft");
    check(settings()[key] === original[key] - 10, `收起宽度选「${mode}」时方向键照常调`);
    await press("Escape");
    check(settings()[key] === original[key], `收起宽度选「${mode}」时按 Esc 还原`);
  }

  fixture.removeAttribute("style");
  await act(async () => applySettings(original));
  window.dispatchEvent(new Event("resize"));
  await until(() => animationsDone(document.querySelector(".island")!), 2000);
}
