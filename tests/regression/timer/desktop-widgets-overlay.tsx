import { act, useState } from "react";
import { createPortal } from "react-dom";
import { FuyuPortal, Menu, installPortal } from "@fuyu/plugin-base/client/ui";
import "@fuyu/plugin-base/client/ui.css";
import {
  DESKTOP_WIDGETS_STORAGE_KEY,
  type DesktopWidgetRect,
  type DesktopWidgetsSettings,
} from "../../../src/desktop/ui/features/desktop-widgets/types";
import { desktopWidgetSlot } from "../../../src/desktop/ui/windows/desktop-widgets/desktopWidgetSlot";
import { until } from "../shared/pollUntil";

type CheckFn = (condition: unknown, label: string) => void;

const BUBBLE = { left: 700, top: 180, width: 140, height: 48 };

function OverlayProbe({ onPick }: { onPick: (id: string) => void }) {
  const [bubble, setBubble] = useState(false);
  return (
    <div className="probe-overlay" style={{ display: "flex", flexDirection: "column", justifyContent: "flex-end", height: "100%" }}>
      <button type="button" className="probe-bubble-toggle" onClick={() => setBubble((value) => !value)}>
        Bubble
      </button>
      <Menu
        trigger={<button type="button" className="probe-menu-trigger">More</button>}
        items={[
          { id: "alpha", label: "Alpha" },
          { id: "beta", label: "Beta" },
          { id: "gamma", label: "Gamma" },
          { id: "delta", label: "Delta" },
          { id: "epsilon", label: "Epsilon" },
        ]}
        onSelect={onPick}
      />
      {bubble && (
        <FuyuPortal>
          <div className="probe-bubble" style={{ position: "fixed", ...BUBBLE }} />
        </FuyuPortal>
      )}
    </div>
  );
}

export async function runDesktopWidgetOverlayChecks({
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
  installPortal(createPortal);
  let picked = "";
  const removeSlot = desktopWidgetSlot.add({
    id: "overlay-probe",
    label: "Overlay Probe",
    sizes: ["s"],
    defaultSize: "s",
    component: () => <OverlayProbe onPick={(id) => { picked = id; }} />,
  });
  const saveSettings = (next: DesktopWidgetsSettings) => {
    localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(next));
    window.dispatchEvent(new StorageEvent("storage", { key: DESKTOP_WIDGETS_STORAGE_KEY }));
  };
  const latest = () => rectHistory[rectHistory.length - 1] ?? [];
  const isCapture = (rects: DesktopWidgetRect[]) =>
    rects.length === 1 && rects[0].x === 0 && rects[0].y === 0
      && rects[0].width === window.innerWidth && rects[0].height === window.innerHeight;
  const probeCard = () => stage.querySelector<HTMLElement>(".desktop-widget-card[data-widget='overlay-probe']");

  try {
    const base = stored();
    const cardCount = base.widgets.length + 1;
    await act(async () => {
      saveSettings({ ...base, widgets: [...base.widgets, { id: "overlay-probe", size: "s", x: 400, y: 160 }] });
    });
    await until(() => probeCard() && latest().length === cardCount);
    const cardBox = probeCard()!.getBoundingClientRect();

    await act(async () => {
      probeCard()!.querySelector<HTMLButtonElement>(".probe-menu-trigger")!.click();
    });
    const menu = await until(() => stage.querySelector<HTMLElement>(".fuyu-ui-menu"));
    await until(() => menu && menu.style.visibility !== "hidden" && isCapture(latest()));
    const menuBox = menu?.getBoundingClientRect();
    const lastItem = menu?.querySelector<HTMLElement>("[data-fuyu-menu-item]:last-of-type");
    const lastBox = lastItem?.getBoundingClientRect();
    const hitAtLastItem = lastBox
      ? document.elementFromPoint(lastBox.left + lastBox.width / 2, lastBox.top + lastBox.height / 2)
      : null;
    check(
      menu !== null
        && menu.closest("[data-fuyu-overlay-root]") === stage.querySelector(".desktop-widgets-root")
        && !probeCard()!.contains(menu)
        && menuBox !== undefined
        && menuBox.bottom > cardBox.bottom
        && lastItem !== null
        && lastItem !== undefined
        && hitAtLastItem !== null
        && lastItem.contains(hitAtLastItem),
      "桌面组件插件的菜单挂到画布根上，超出卡片的部分不被裁掉、点得到",
    );
    check(isCapture(latest()), "插件菜单开着时整块画布接住点击，点外面能关掉菜单而不是穿透到桌面");

    await act(async () => {
      lastItem?.click();
    });
    await until(() => !stage.querySelector(".fuyu-ui-menu") && latest().length === cardCount);
    check(
      picked === "epsilon" && !stage.querySelector(".fuyu-ui-menu") && latest().length === cardCount,
      "点超出卡片的菜单项能选中，菜单关掉后命中区回到只有卡片",
    );

    await act(async () => {
      probeCard()!.querySelector<HTMLButtonElement>(".probe-menu-trigger")!.click();
    });
    await until(() => isCapture(latest()));
    await act(async () => {
      stage.querySelector(".desktop-widgets-root")!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, clientX: 1000, clientY: 600 }));
    });
    await until(() => !stage.querySelector(".fuyu-ui-menu") && latest().length === cardCount);
    check(
      !stage.querySelector(".fuyu-ui-menu") && latest().length === cardCount,
      "菜单开着时点画布空白处先关掉菜单，之后空白处恢复穿透",
    );

    await act(async () => {
      probeCard()!.querySelector<HTMLButtonElement>(".probe-bubble-toggle")!.click();
    });
    await until(() => latest().length === cardCount + 1);
    const bubbleRect = latest()[cardCount];
    check(
      latest().length === cardCount + 1
        && bubbleRect.x === BUBBLE.left
        && bubbleRect.y === BUBBLE.top
        && bubbleRect.width === BUBBLE.width
        && bubbleRect.height === BUBBLE.height,
      "插件用 FuyuPortal 自己画在卡片外的浮层加进命中区，不占住整块画布",
    );
    await act(async () => {
      probeCard()!.querySelector<HTMLButtonElement>(".probe-bubble-toggle")!.click();
    });
    await until(() => latest().length === cardCount);
    check(latest().length === cardCount, "自画浮层关掉后命中区跟着收回");

    await act(async () => {
      saveSettings({ ...stored(), widgets: stored().widgets.filter((item) => item.id !== "overlay-probe") });
    });
    await until(() => !probeCard());
  } finally {
    removeSlot();
  }
}
