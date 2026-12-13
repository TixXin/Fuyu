import { act } from "react";
import type { IslandNotice } from "../../../src/desktop/ui/lib/island-notices/service";

type CheckEnv = {
  summary: () => HTMLElement;
  bar: () => DOMRect;
  wrapped: () => HTMLElement | null;
  button: () => HTMLButtonElement;
  check: (condition: unknown, label: string) => void;
  waitFor: (condition: () => boolean, label: string, timeout?: number) => Promise<void>;
  settle: () => Promise<void>;
  postPlugin: (notice: IslandNotice) => void;
};

export async function runPluginNoticeChecks({ summary, bar, wrapped, button, check, waitFor, settle, postPlugin }: CheckEnv) {
  const host = summary();
  const starts: string[] = [];
  const onStart = (event: AnimationEvent) => {
    if (event.animationName === "islandMessageTextEnter" || event.animationName === "islandSummaryEnter") {
      starts.push(event.animationName);
    }
  };
  host.addEventListener("animationstart", onStart);
  try {
    await act(async () => {
      postPlugin({
        pluginId: "@fuyu/weather",
        pluginName: { "zh-CN": "天气", en: "Weather" },
        title: "极端天气提醒",
        body: "杭州 预计 14:00 前后有强降雨，外出请提前做好防护并注意安全，尽量避开积水路段",
        durationMs: 10_000,
        actions: [],
      });
    });
    await settle();
    await waitFor(() => Boolean(wrapped()) && bar().height > 38, "长天气插件通知在一行预览下换行并撑高");
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 450));
    });
    const textStarts = starts.filter((name) => name === "islandMessageTextEnter").length;
    const rowStarts = starts.filter((name) => name === "islandSummaryEnter").length;
    const row = host.querySelector<HTMLElement>(".island-message-preview");
    check(textStarts <= 1 && rowStarts <= 1, `长天气插件通知换行后不重播入场动画（text=${textStarts}, row=${rowStarts}）`);
    check(!row?.classList.contains("island__summary-row--animated"), "长天气插件通知入场完成后清理 animated 类");
    await act(async () => button().click());
    await settle();
    await waitFor(() => bar().width === 280 && bar().height === 38, "关闭天气插件通知后岛回到原尺寸");
  } finally {
    host.removeEventListener("animationstart", onStart);
  }
}
