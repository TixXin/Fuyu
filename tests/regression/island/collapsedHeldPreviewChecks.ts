import { act } from "react";
import { emit } from "@tauri-apps/api/event";
import type { IslandNotice } from "../../../src/desktop/ui/lib/island-notices/service";
import { applyDocumentSkin } from "../../../src/desktop/ui/lib/theme/useWindowSkin";

type HeldCheckEnv = {
  summary: () => HTMLElement;
  bar: () => DOMRect;
  wrapped: () => HTMLElement | null;
  check: (condition: unknown, label: string) => void;
  waitFor: (condition: () => boolean, label: string, timeout?: number) => Promise<void>;
  settle: () => Promise<void>;
  postPlugin: (notice: IslandNotice) => void;
  hasLivePlugin: () => boolean;
};

const HELD_LONG_BODY = "明天下午三点一起讨论新项目的设计方案，记得带上之前整理的资料。会议室改到三楼东侧，投影仪已经借好了，需要提前十分钟到场调试。另外请把上周的评审意见汇总成一页，方便大家对照着看。散会后还要和市场部确认发布时间，再把定下来的日期同步到群里，顺便提醒设计组周五之前交终稿，测试组下周一开始回归，有问题随时在群里说。";

async function nextFrames() {
  await act(async () => {
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

export async function runHeldPreviewChecks({ summary, bar, wrapped, check, waitFor, settle, postPlugin, hasLivePlugin }: HeldCheckEnv) {
  try {
    await act(async () => {
      postPlugin({
        pluginId: "@fuyu/messages-test",
        pluginName: { "zh-CN": "微信", en: "WeChat" },
        title: "项目群超长消息",
        body: HELD_LONG_BODY,
        durationMs: 700,
        actions: [],
      });
    });
    await settle();
    await waitFor(() => Boolean(wrapped()) && bar().width === 520 && bar().height === 92 && hasLivePlugin(), "悬停测试的超长消息加宽换行并长到高度上限");

    await act(async () => {
      await emit("island-hover-changed", true);
    });
    const before = wrapped()!;
    before.scrollTop = 24;
    check(before.scrollTop > 0, "悬停续住前超长消息框内可以滚动");

    await waitFor(() => !hasLivePlugin(), "原消息到达消失时间，切换为悬停续住", 3000);
    await nextFrames();

    const after = wrapped();
    check(bar().width === 520 && bar().height === 92, `悬停超过消失时间后保持 520×92 布局不缩回一行（当前 ${bar().width}×${bar().height}）`);
    check(Boolean(after) && after!.scrollHeight > after!.clientHeight + 10 && getComputedStyle(after!).overflowY === "auto" && getComputedStyle(after!).pointerEvents === "auto", "悬停超过消失时间后仍换行且可滚动");
    check(after === before && after!.scrollTop > 0, "悬停续住瞬间未卸载节点且保留滚动位置");

    await act(async () => {
      applyDocumentSkin("onyx");
    });
    await nextFrames();
    const onyxWrap = wrapped();
    check(bar().width === 520 && bar().height === 92 && Boolean(onyxWrap) && onyxWrap!.scrollHeight > onyxWrap!.clientHeight + 10, "曜石风格下悬停续住同样保持加宽换行与可滚动");
    await act(async () => {
      applyDocumentSkin("default");
    });
    await nextFrames();

    await act(async () => {
      await emit("island-hover-changed", false);
    });
    await waitFor(() => bar().width === 280 && bar().height === 38 && !summary().querySelector(".island-message-preview"), "移开鼠标后按剩余时间收起并恢复原尺寸", 3000);
    check(!summary().querySelector(".island-message-preview") && bar().width === 280 && bar().height === 38, "悬停续住的消息移开后干净收起");
  } finally {
    applyDocumentSkin("default");
    await act(async () => {
      await emit("island-hover-changed", false);
    });
  }
}
