import type { ClipboardCaptured, ClipboardText } from "@fuyu/plugin-services";
import { bool, integer, text } from "./model.ts";
import type { BuiltinSurface, SurfaceHub } from "./surfaces.ts";

export const CLIPBOARD_OWNER = "builtin:clipboard";
export const CLIPBOARD_SURFACE = "clipboard";

export interface ClipboardClient {
  history(params: { limit?: number }): Promise<{ items: ClipboardText[] }>;
  copyText(params: { text: string }): Promise<unknown>;
  pasteText(params: { text: string; enter?: boolean }): Promise<unknown>;
  on(event: "captured", listener: (data: ClipboardCaptured) => void): () => unknown;
}

export function clipboardSurface(clipboard: ClipboardClient): BuiltinSurface {
  return {
    plugin: CLIPBOARD_OWNER,
    surface: CLIPBOARD_SURFACE,
    title: { "zh-CN": "剪贴板", en: "Clipboard" },
    card: null,
    events: ["captured"],
    methods: {
      history: {
        level: "read",
        async run(params) {
          const limit = integer(params, "limit", 1, 50, true);
          const { items } = await clipboard.history(limit === undefined ? {} : { limit });
          const shown = items.filter((item) => item.masked !== true);
          return {
            items: shown.map(({ id, text: value, truncated, copiedAt, favorite }) => ({ id, text: value, truncated, copiedAt, favorite })),
            hidden: items.length - shown.length,
          };
        },
      },
      copyText: {
        level: "write",
        bucket: "discrete",
        run: (params) => clipboard.copyText({ text: text(params, "text", 32_768) as string }),
      },
      pasteText: {
        level: "control",
        bucket: "discrete",
        run: (params) => clipboard.pasteText({ text: text(params, "text", 32_768) as string, enter: bool(params, "enter") === true }),
      },
    },
  };
}

export function forwardClipboard(clipboard: ClipboardClient, hub: SurfaceHub): () => unknown {
  return clipboard.on("captured", (data) => {
    if (data.masked || data.kind !== "text") return;
    void hub.publish(CLIPBOARD_OWNER, CLIPBOARD_SURFACE, "captured", { id: data.id, copiedAt: data.copiedAt, bytes: data.bytes });
  });
}
