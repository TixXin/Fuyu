import { act } from "react";
import {
  DESKTOP_WIDGETS_STORAGE_KEY,
  type DesktopWidgetRect,
  type DesktopWidgetsSettings,
} from "../../../src/desktop/ui/features/desktop-widgets/types";
import { DESKTOP_RESIZE_DIRECTIONS } from "../../../src/desktop/ui/features/desktop-widgets/layout";
import { desktopWidgetSlot } from "../../../src/desktop/ui/windows/desktop-widgets/desktopWidgetSlot";
import { until } from "../shared/pollUntil";
import { runDesktopWidgetArrangeChecks } from "./desktop-widgets-arrange";
import { runDesktopWidgetBoundsChecks } from "./desktop-widgets-bounds";
import { runDesktopWidgetOverlayChecks } from "./desktop-widgets-overlay";
import { runDesktopWidgetTimerChecks } from "./desktop-widgets-timers";

type CheckFn = (condition: unknown, label: string) => void;

export async function runDesktopWidgetContainerChecks({
  stage,
  stored,
  rectHistory,
  check,
}: {
  stage: HTMLElement;
  stored: () => DesktopWidgetsSettings;
  rectHistory: DesktopWidgetRect[][];
  check: CheckFn;
}) {
  let reportedDims = { width: 0, height: 0, chrome: "" };
  let innerClicks = 0;

  const removeSlot = desktopWidgetSlot.add({
    id: "blank-probe",
    label: "Blank Probe",
    sizes: ["m"],
    defaultSize: "m",
    defaultChrome: "frameless",
    lockChrome: true,
    resizable: { minWidth: 160, minHeight: 112, maxWidth: 480, maxHeight: 320, step: 16 },
    component: ({ width, height, chrome }) => {
      reportedDims = { width, height, chrome };
      return (
        <div style={{ width: "100%", height: "100%" }}>
          <div data-fuyu-drag-handle="true" className="probe-drag">
            <button type="button" className="probe-inner-btn" onClick={() => { innerClicks += 1; }}>
              Act
            </button>
          </div>
        </div>
      );
    },
  });

  const saveSettings = (next: DesktopWidgetsSettings) => {
    localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(next));
    window.dispatchEvent(new StorageEvent("storage", { key: DESKTOP_WIDGETS_STORAGE_KEY }));
  };

  try {
    const base = stored();
    await act(async () => {
      saveSettings({
        ...base,
        widgets: [
          ...base.widgets,
          {
            id: "blank-probe",
            size: "m",
            x: 400,
            y: 160,
            width: 240,
            height: 160,
            appearance: { material: "solid", opacity: 90 },
          },
        ],
      });
    });

    const probeCard = () => stage.querySelector<HTMLElement>(".desktop-widget-card[data-widget='blank-probe']");
    await until(() => Boolean(probeCard()));
    const el = probeCard()!;
    const styles = window.getComputedStyle(el);

    check(
      el.dataset.material === "frameless"
        && el.dataset.chromeLocked === "true"
        && styles.paddingTop === "0px"
        && styles.paddingLeft === "0px"
        && styles.borderTopLeftRadius === "0px"
        && styles.borderTopWidth === "0px"
        && reportedDims.width === 240
        && reportedDims.height === 160
        && reportedDims.chrome === "frameless",
      "frameless 彻底空白无内边距圆角边框，且 lockChrome 锁定不被材质覆盖",
    );

    check(
      !el.querySelector("[data-action='appearance']")
        && el.querySelector(".desktop-widget-card__bar")!.getBoundingClientRect().bottom <= el.getBoundingClientRect().top + 1.5,
      "无 configSchema 的 lockChrome 卡片隐藏外观按钮并将非锁定工具条外置到卡片上方",
    );

    const rectCountBeforeHover = rectHistory.length;
    await act(async () => {
      el.dispatchEvent(new PointerEvent("pointerover", { bubbles: true }));
    });
    await until(() => rectHistory.length > rectCountBeforeHover);
    const hoveredRects = rectHistory[rectHistory.length - 1] ?? [];
    check(
      hoveredRects.length === base.widgets.length + 2,
      "悬停外置工具条卡片时将浮动工具条区域纳入原生点击穿透矩形",
    );
    await act(async () => {
      el.dispatchEvent(new PointerEvent("pointerout", { bubbles: true }));
    });

    const handles = DESKTOP_RESIZE_DIRECTIONS.map((dir) =>
      el.querySelector<HTMLElement>(`.desktop-widget-card__resize-handle[data-resize-dir='${dir}']`),
    );
    check(
      handles.every(Boolean) && !el.querySelector(".desktop-widget-card__resize"),
      "移除右下角固定手柄，渲染全部 8 个方向的透明边缘缩放命中区",
    );

    const nwHandle = el.querySelector<HTMLElement>("[data-resize-dir='nw']")!;
    await act(async () => {
      nwHandle.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, pointerId: 3, clientX: 400, clientY: 160 }));
      nwHandle.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, button: 0, pointerId: 3, clientX: 352, clientY: 128 }));
      nwHandle.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, button: 0, pointerId: 3, clientX: 352, clientY: 128 }));
    });
    const afterResize = stored().widgets.find((item) => item.id === "blank-probe");
    check(
      afterResize !== undefined
        && afterResize.x === 352
        && afterResize.y === 128
        && afterResize.width === 288
        && afterResize.height === 192,
      "向西北角缩放同步更新坐标与尺寸且右下锚点不动",
    );

    const innerBtn = el.querySelector<HTMLButtonElement>(".probe-inner-btn")!;
    await act(async () => {
      innerBtn.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, pointerId: 4, clientX: 370, clientY: 145 }));
      innerBtn.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, button: 0, pointerId: 4, clientX: 430, clientY: 195 }));
      innerBtn.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, button: 0, pointerId: 4, clientX: 430, clientY: 195 }));
      innerBtn.click();
    });
    const afterBtnClick = stored().widgets.find((item) => item.id === "blank-probe");
    check(
      innerClicks === 1 && afterBtnClick?.x === 352 && afterBtnClick?.y === 128,
      "自定义拖动手柄内的交互按钮点击不误触发拖动",
    );

    const dragZone = el.querySelector<HTMLElement>(".probe-drag")!;
    await act(async () => {
      dragZone.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, pointerId: 5, clientX: 380, clientY: 150 }));
      dragZone.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, button: 0, pointerId: 5, clientX: 428, clientY: 182 }));
      dragZone.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, button: 0, pointerId: 5, clientX: 428, clientY: 182 }));
    });
    const afterCustomDrag = stored().widgets.find((item) => item.id === "blank-probe");
    check(
      afterCustomDrag?.x === 400 && afterCustomDrag?.y === 160,
      "无框插件标注 data-fuyu-drag-handle 后可直接拖动并吸附网格",
    );

    await act(async () => {
      saveSettings({ ...stored(), locked: true });
    });
    await until(() => !probeCard()?.querySelector(".desktop-widget-card__bar"));
    check(
      !probeCard()?.querySelector(".desktop-widget-card__bar")
        && !probeCard()?.querySelector(".desktop-widget-card__resize-handle"),
      "锁定态下 lockChrome 卡片彻底隐藏宿主工具条与缩放命中区",
    );

    await act(async () => {
      saveSettings({
        ...stored(),
        locked: false,
        widgets: stored().widgets.filter((item) => item.id !== "blank-probe"),
      });
    });
    await until(() => !probeCard());
  } finally {
    removeSlot();
  }
  await runDesktopWidgetOverlayChecks({ stage, stored, rectHistory, check });
  await runDesktopWidgetArrangeChecks({ stage, stored, check });
  await runDesktopWidgetBoundsChecks({ stage, stored, check });
  await runDesktopWidgetTimerChecks({ stage, stored, check });
}
