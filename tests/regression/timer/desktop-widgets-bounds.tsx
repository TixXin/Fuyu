import { act } from "react";
import { desktopRectsCollide } from "../../../src/desktop/ui/features/desktop-widgets/arrange";
import { desktopWidgetDimensions } from "../../../src/desktop/ui/features/desktop-widgets/layout";
import {
  DESKTOP_WIDGETS_STORAGE_KEY,
  type DesktopWidgetItem,
  type DesktopWidgetRect,
  type DesktopWidgetsSettings,
} from "../../../src/desktop/ui/features/desktop-widgets/types";
import type { DesktopWidgetSlotProps } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { desktopWidgetSlot } from "../../../src/desktop/ui/windows/desktop-widgets/desktopWidgetSlot";
import { until } from "../shared/pollUntil";

type CheckFn = (condition: unknown, label: string) => void;

const rectOf = (item: DesktopWidgetItem | undefined): DesktopWidgetRect =>
  item ? { x: item.x, y: item.y, ...desktopWidgetDimensions(item.size, item) } : { x: 0, y: 0, width: 0, height: 0 };

export async function runDesktopWidgetBoundsChecks({
  stage,
  stored,
  check,
}: {
  stage: HTMLElement;
  stored: () => DesktopWidgetsSettings;
  check: CheckFn;
}) {
  const latest = new Map<string, DesktopWidgetSlotProps>();
  const Probe = (props: DesktopWidgetSlotProps) => {
    latest.set(props.instanceId, props);
    return <div className="bounds-probe" />;
  };
  const meta = {
    label: "Pin",
    sizes: ["m" as const],
    defaultSize: "m" as const,
    defaultDimensions: { width: 250, height: 170 },
    defaultAnchor: "top-left" as const,
    resizable: { minWidth: 160, minHeight: 112, maxWidth: 480, maxHeight: 320, step: 16 },
    component: Probe,
  };
  const removePinned = desktopWidgetSlot.registry.add("desktop.widget/v1", { ...meta, id: "bounds-probe" }, "@ann/pin", {
    external: true,
    permissions: ["desktop:bounds"],
  });
  const removePlain = desktopWidgetSlot.registry.add("desktop.widget/v1", { ...meta, id: "bounds-plain", defaultAnchor: undefined }, "@ann/plain", {
    external: true,
  });
  const saveSettings = (next: DesktopWidgetsSettings) => {
    localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(next));
    window.dispatchEvent(new StorageEvent("storage", { key: DESKTOP_WIDGETS_STORAGE_KEY }));
  };
  const item = (id: string) => stored().widgets.find((entry) => entry.id === id);
  const initial = stored();

  try {
    await act(async () => {
      saveSettings({
        ...initial,
        locked: false,
        monitorKey: null,
        widgets: [
          { id: "todos", size: "m", x: 32, y: 32 },
          { id: "bounds-probe", size: "m", x: 928, y: 32, fresh: true },
          { id: "bounds-plain", size: "m", x: 928, y: 400 },
        ],
      });
    });
    await until(() => item("bounds-probe")?.fresh === undefined && latest.has("bounds-probe") && latest.has("bounds-plain"));
    const placed = item("bounds-probe");
    check(
      placed?.width === 256
        && placed.height === 176
        && placed.x < 640
        && !desktopRectsCollide(rectOf(placed), rectOf(item("todos")), 16),
      "插件 defaultDimensions / defaultAnchor 决定新卡片的尺寸和停靠，并避开已有卡片",
    );
    check(
      latest.get("bounds-probe")?.x === placed?.x && latest.get("bounds-probe")?.locked === false,
      "桌面插槽把卡片位置和锁定状态传给插件",
    );

    let result = latest.get("bounds-probe")!.requestBounds({ x: 400, y: 400, width: 320 });
    await until(() => item("bounds-probe")?.x === 400);
    check(
      result.applied && !result.reason && item("bounds-probe")?.y === 400 && item("bounds-probe")?.width === 320,
      "声明 desktop:bounds 的插件可以把自己挪到空位并改尺寸",
    );

    result = latest.get("bounds-probe")!.requestBounds({ x: 48, y: 48 });
    await until(() => item("bounds-probe")?.x !== 400);
    check(
      result.applied && result.reason === "clamped" && !desktopRectsCollide(rectOf(item("bounds-probe")), rectOf(item("todos")), 16),
      "插件请求压到别的卡片时被推到最近空位并标 clamped",
    );

    const plain = latest.get("bounds-plain")!.requestBounds({ x: 640 });
    check(!plain.applied && plain.reason === "permission-undeclared", "没声明 desktop:bounds 的插件请求被拒");

    const beforeRename = stored();
    await act(async () => {
      saveSettings({ ...beforeRename, widgets: [...beforeRename.widgets.filter((entry) => entry.id !== "bounds-plain"), { id: "@ann/plain", pluginId: "@ann/plain", size: "m", x: 928, y: 400 }] });
    });
    await until(() => item("@ann/plain")?.widgetId === "bounds-plain" && latest.has("@ann/plain"));
    check(
      item("@ann/plain")?.widgetId === "bounds-plain"
        && latest.has("@ann/plain")
        && item("@ann/plain")?.x === 928
        && item("@ann/plain")?.y === 400,
      "按包名存下的旧卡片在插件登记后认回真正的组件，位置不变",
    );
    await act(async () => { saveSettings(beforeRename); });

    await act(async () => {
      saveSettings({ ...stored(), locked: true });
    });
    await until(() => latest.get("bounds-probe")?.locked === true);
    const lockedResult = latest.get("bounds-probe")!.requestBounds({ x: 800 });
    check(!lockedResult.applied && lockedResult.reason === "locked", "锁定位置时插件请求被拒");

    await act(async () => {
      saveSettings({ ...stored(), locked: false });
    });
    await until(() => latest.get("bounds-probe")?.locked === false);
    const reasons: (string | undefined)[] = [];
    for (let i = 0; i < 9; i += 1) reasons.push(latest.get("bounds-probe")!.requestBounds({ y: 400 + (i % 2) * 64 }).reason);
    check(reasons.slice(0, 8).every((reason) => reason !== "rate-limited") && reasons[8] === "rate-limited", "每张卡片 10 秒内最多 10 次请求");
  } finally {
    await act(async () => {
      saveSettings(initial);
    });
    removePinned();
    removePlain();
    await until(() => !stage.querySelector(".bounds-probe"));
  }
}
