import { BRAND_ICONS } from "../../data/siteData";
import type { DemoMessage } from "../../data/sandboxDemo";
import type { TodoItem } from "./sandboxTypes";

export const APPROVAL_QUEUE = [
  { agent: "Claude Code", icon: BRAND_ICONS.claude, host: "local · Fuyu", command: "pnpm heavy -- cargo test --manifest-path src-tauri/Cargo.toml" },
  { agent: "Codex CLI", icon: BRAND_ICONS.codex, host: "ssh://gpu-node-02", command: "git commit -m 'feat(plugins): expose v3 telemetry slot'" },
  { agent: "Cursor", icon: BRAND_ICONS.cursor, host: "local · webview", command: "pnpm test:changed && pnpm mq:pending" },
];

export const INITIAL_TODOS: TodoItem[] = [
  { id: "t-1", titleZh: "写完发布说明", titleEn: "Finish release notes", done: false, pinned: true },
  { id: "t-2", titleZh: "回复 issue #44", titleEn: "Reply to issue #44", done: false, pinned: false, temp: true },
  { id: "t-3", titleZh: "给插件市场加搜索", titleEn: "Add search to plugin market", done: false, pinned: false },
  { id: "t-4", titleZh: "验收 macOS 像素水母图标", titleEn: "Verify macOS pixel jellyfish", done: true, pinned: false },
];

export const INITIAL_NOTE = "• Fuyu v3 Cordis 内核已稳定，待真机验收\n• 剪贴板快捷键：Ctrl+Shift+V";

export function incomingMessage(): DemoMessage {
  return {
    id: `m-${Date.now()}`,
    app: "QQ",
    appZh: "QQ",
    icon: BRAND_ICONS.qq,
    color: "#38BDF8",
    senderZh: "小林",
    senderEn: "Lin",
    textZh: "下午三点的评审，会议室改到 302 了",
    textEn: "3 PM design review moved to Room 302",
    time: "10:24",
    unread: true,
  };
}

export function replyMessage(text: string, zh: boolean): DemoMessage {
  return {
    id: `m-${Date.now()}`,
    app: "WeChat",
    appZh: "已回复",
    icon: BRAND_ICONS.wechat,
    color: "#5ed69e",
    senderZh: "我 → 小林",
    senderEn: "Me → Lin",
    textZh: text,
    textEn: text,
    time: zh ? "刚刚" : "now",
    unread: false,
  };
}
