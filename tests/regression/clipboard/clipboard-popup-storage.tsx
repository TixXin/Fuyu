import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { en } from "../../../src/desktop/ui/i18n/sections/clipboard";
import { ClipboardPopup } from "../../../src/desktop/ui/features/clipboard/ClipboardPopup";
import type { ClipboardHistoryItem } from "../../../src/desktop/ui/features/clipboard/api";

type Check = (condition: unknown, label: string) => void;

const FRAME = "storage";
const BROKEN = "clipboard-history.db.broken-1796000000000";

export async function renderStorageFrame(host: HTMLElement, items: readonly ClipboardHistoryItem[], automated: boolean) {
  const wrap = document.createElement("div");
  wrap.innerHTML = "<p class=\"caption\">历史数据库坏了，从旧备份恢复</p>";
  const box = document.createElement("div");
  box.className = "frame frame--standard";
  box.id = `frame-${FRAME}`;
  wrap.append(box);
  host.append(wrap);
  const root = createRoot(box);
  const render = () => root.render(
    <StrictMode><I18nProvider>
      <ClipboardPopup
        items={items}
        snippets={[]}
        openCount={0}
        wide={false}
        storageNotice={{ brokenFile: BROKEN, restored: 482, at: 1_796_000_000_000 }}
        onPaste={() => {}}
        onPasteSnippet={() => {}}
        onPasteSequence={() => {}}
        onClose={() => {}}
        onToggleFavorite={() => {}}
      />
    </I18nProvider></StrictMode>,
  );
  if (automated) await act(async () => render());
  else render();
}

export async function checkStorageNotice(check: Check, calls: string[]) {
  const bar = () => document.querySelector<HTMLElement>(`#frame-${FRAME} .clipboard-popup__pausebar[role="alert"]`);
  check(!document.querySelector('#frame-dark .clipboard-popup__pausebar[role="alert"]'), "没有存储提示时不显示提示条");
  check(bar()?.textContent?.includes(BROKEN) && bar()?.textContent?.includes("恢复了 482 条"), "库坏了：列表上方说明改名留下的文件和从旧备份恢复了几条");
  const english = en.popup.storageRecovered(BROKEN, 482);
  check(english.includes(BROKEN) && english.includes("482 entries were restored") && en.popup.storageRecovered(BROKEN, 0).includes("starts empty") && en.popup.storageDismiss === "Got it",
    "英文文案同样写出文件名和条数，没有备份时说历史从空开始");
  check(bar()?.querySelector("button")?.textContent === "知道了", "提示条带一个「知道了」按钮");
  await act(async () => { bar()!.querySelector<HTMLButtonElement>("button")!.click(); });
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
  check(calls.some((call) => call.startsWith("ipc:dismiss_clipboard_storage_notice")), "点「知道了」让 Rust 清掉提示");
}
