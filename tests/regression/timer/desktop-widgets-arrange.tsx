import { act } from "react";
import { desktopRectsCollide } from "../../../src/desktop/ui/features/desktop-widgets/arrange";
import { desktopWidgetDimensions } from "../../../src/desktop/ui/features/desktop-widgets/layout";
import {
  DESKTOP_WIDGETS_STORAGE_KEY,
  type DesktopWidgetItem,
  type DesktopWidgetRect,
  type DesktopWidgetsSettings,
} from "../../../src/desktop/ui/features/desktop-widgets/types";
import { until } from "../shared/pollUntil";

type CheckFn = (condition: unknown, label: string) => void;

const rectOf = (item: DesktopWidgetItem | undefined): DesktopWidgetRect =>
  item ? { x: item.x, y: item.y, ...desktopWidgetDimensions(item.size, item) } : { x: 0, y: 0, width: 0, height: 0 };

function pointer(type: string, pointerId: number, clientX: number, clientY: number) {
  return new PointerEvent(type, { bubbles: true, button: 0, pointerId, clientX, clientY });
}

export async function runDesktopWidgetArrangeChecks({
  stage,
  stored,
  check,
}: {
  stage: HTMLElement;
  stored: () => DesktopWidgetsSettings;
  check: CheckFn;
}) {
  const saveSettings = (next: DesktopWidgetsSettings) => {
    localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(next));
    window.dispatchEvent(new StorageEvent("storage", { key: DESKTOP_WIDGETS_STORAGE_KEY }));
  };
  const card = (id: string) => stage.querySelector<HTMLElement>(`.desktop-widget-card[data-instance='${id}']`);
  const item = (id: string) => stored().widgets.find((entry) => entry.id === id);
  const ghost = () => stage.querySelector<HTMLElement>(".desktop-widgets-arrange__ghost");
  const guides = (selector: string) => stage.querySelectorAll(`.desktop-widgets-arrange__guide${selector}`).length;

  const initial = stored();
  await act(async () => {
    saveSettings({
      ...initial,
      locked: false,
      monitorKey: null,
      widgets: [
        { id: "todos", size: "m", x: 32, y: 32 },
        { id: "system-status", size: "s", x: 400, y: 32 },
      ],
    });
  });
  await until(() => card("todos")?.style.left === "32px" && card("system-status")?.style.left === "400px");

  const sysDrag = () => card("system-status")!.querySelector<HTMLElement>(".desktop-widget-card__drag")!;
  await act(async () => {
    sysDrag().dispatchEvent(pointer("pointerdown", 11, 500, 40));
    sysDrag().dispatchEvent(pointer("pointermove", 11, 148, 56));
  });
  const overlapGhost = ghost();
  check(
    overlapGhost?.dataset.ghost === "moved"
      && !desktopRectsCollide(
        {
          x: parseFloat(overlapGhost.style.left),
          y: parseFloat(overlapGhost.style.top),
          width: parseFloat(overlapGhost.style.width),
          height: parseFloat(overlapGhost.style.height),
        },
        rectOf(item("todos")),
      )
      && window.getComputedStyle(overlapGhost).animationName === "none",
    "拖到会重叠的位置时显示预计落点占位框，占位框不压住别的卡片，关闭动效时不做淡入",
  );
  await act(async () => {
    sysDrag().dispatchEvent(pointer("pointerup", 11, 148, 56));
  });
  const afterDrop = item("system-status");
  check(
    afterDrop !== undefined
      && !desktopRectsCollide(rectOf(afterDrop), rectOf(item("todos")), 16)
      && afterDrop.x === 48
      && afterDrop.y === 224
      && !ghost(),
    "松手后卡片落到占位框处，与其他卡片不重叠并保留 16px 间距，占位框消失",
  );

  await act(async () => {
    sysDrag().dispatchEvent(pointer("pointerdown", 12, 100, 240));
    sysDrag().dispatchEvent(pointer("pointermove", 12, 423, 50));
  });
  check(
    !ghost() && guides("[data-kind='gap'][data-axis='x']") === 1 && guides("[data-kind='edge'][data-axis='y']") >= 1,
    "贴近其他卡片边缘时出现间距参考线和顶边对齐线",
  );
  await act(async () => {
    sysDrag().dispatchEvent(pointer("pointerup", 12, 423, 50));
  });
  check(
    item("system-status")?.x === 368 && item("system-status")?.y === 32 && guides("") === 0,
    "8px 内吸附到邻卡右边并保留统一间距，松手后参考线消失",
  );

  const eastHandle = card("todos")!.querySelector<HTMLElement>(".desktop-widget-card__resize-handle[data-resize-dir='e']")!;
  await act(async () => {
    eastHandle.dispatchEvent(pointer("pointerdown", 13, 352, 100));
    eastHandle.dispatchEvent(pointer("pointermove", 13, 512, 100));
  });
  check(ghost()?.dataset.ghost === "moved", "改尺寸会压住邻卡时显示占位框");
  await act(async () => {
    eastHandle.dispatchEvent(pointer("pointerup", 13, 512, 100));
  });
  const grown = item("todos");
  check(
    grown?.width === 480 && !desktopRectsCollide(rectOf(grown), rectOf(item("system-status")), 16),
    "改尺寸后与邻卡相交时被挤到最近空位，尺寸保留且不重叠",
  );

  const before = stored();
  await act(async () => {
    saveSettings({
      ...before,
      widgets: [
        { id: "todos", size: "m", x: 32, y: 32 },
        { id: "system-status", size: "s", x: 64, y: 48, monitorKey: "9999,0:800x600" },
      ],
    });
  });
  await until(() => card("todos")?.style.left === "32px" && Boolean(card("system-status")));
  const boxA = card("todos")!.getBoundingClientRect();
  const boxB = card("system-status")!.getBoundingClientRect();
  check(
    !desktopRectsCollide(
      { x: boxA.left, y: boxA.top, width: boxA.width, height: boxA.height },
      { x: boxB.left, y: boxB.top, width: boxB.width, height: boxB.height },
    )
      && item("system-status")?.x === 64
      && item("system-status")?.y === 48,
    "拔屏回落到本屏的卡片避开原有卡片显示，且不覆写它记住的位置",
  );

  await act(async () => {
    saveSettings(initial);
  });
}
