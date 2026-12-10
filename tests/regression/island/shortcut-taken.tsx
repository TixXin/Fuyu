import { act, StrictMode, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { ClipboardShortcutRows } from "../../../src/desktop/ui/features/clipboard/ClipboardShortcutRows";
import { DEFAULT_CLIPBOARD_HISTORY } from "../../../src/desktop/ui/features/clipboard/settings";
import { TranslationShortcutRows } from "../../../src/desktop/ui/features/translation/TranslationShortcutRows";
import { DEFAULT_SETTINGS as TRANSLATION_DEFAULTS } from "../../../src/desktop/ui/lib/ai-services/storage";
import { APPROVAL_HOTKEYS } from "../../../src/desktop/ui/features/agent-status/approvals/api";
import { findShortcutConflicts, findShortcutOwner, type ShortcutOwner } from "../../../src/desktop/ui/lib/shortcut/conflicts";
import { shortcutLabel } from "../../../src/desktop/ui/lib/shortcut/shortcut";
import { ShortcutConflictsBanner } from "../../../src/desktop/ui/windows/settings/ShortcutConflictsBanner";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });

const RAW = "HotKey already registered: HotKey { mods: Modifiers(CONTROL | SHIFT), key: KeyF, id: 34078744 }";
const savedLocale = localStorage.getItem(LOCALE_STORAGE_KEY);
window.addEventListener("beforeunload", () => {
  if (savedLocale === null) localStorage.removeItem(LOCALE_STORAGE_KEY);
  else localStorage.setItem(LOCALE_STORAGE_KEY, savedLocale);
});

let other: "release" | "development" | null = null;
const trayActions: unknown[] = [];
mockIPC((command, args) => {
  switch (command) {
    case "set_translation_shortcut":
      return Promise.reject({ code: "shortcut.taken", args: { shortcut: "Ctrl+Shift+F" }, detail: RAW, message: "The shortcut Ctrl+Shift+F is taken or cannot be registered." });
    case "set_translation_selection_shortcut": return (args as { shortcut: string }).shortcut;
    case "get_clipboard_shortcut_error": return "taken";
    case "get_other_fuyu": return other;
    case "tray_menu_action": trayActions.push(args); return null;
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows("settings");

function DuplicateConflictHarness() {
  const [translation, setTranslation] = useState({ ...TRANSLATION_DEFAULTS, selectionShortcut: "Ctrl+Alt+E" });
  const approvalOwners: ShortcutOwner[] = APPROVAL_HOTKEYS.map(({ action, shortcut }) => ({
    id: `approval:${action}`,
    label: `AI Agent 审批卡片 · ${action === "allow" ? "允许" : action === "deny" ? "拒绝" : "到终端"}`,
    shortcut,
    home: "agentApprovals",
  }));
  const owners: ShortcutOwner[] = [
    { id: "window", label: "打开快捷翻译", shortcut: translation.shortcut, home: "translation" },
    { id: "selection", label: "翻译选中文字", shortcut: translation.selectionShortcut, home: "translation" },
    ...approvalOwners,
  ];
  const takenBy = (shortcut: string, selfId: string) => findShortcutOwner(shortcut, owners, selfId);
  const conflicts = findShortcutConflicts(owners);
  return (
    <div style={{ width: 340, padding: 16, display: "grid", gap: 16 }}>
      <ShortcutConflictsBanner conflicts={conflicts} onOpenPage={() => {}} />
      <TranslationShortcutRows settings={translation} onSettingsChange={setTranslation} takenBy={takenBy} />
    </div>
  );
}

function Rows() {
  const [translation, setTranslation] = useState(TRANSLATION_DEFAULTS);
  return (
    <div style={{ width: 340, padding: 16, display: "grid", gap: 16 }}>
      <TranslationShortcutRows settings={translation} onSettingsChange={setTranslation} takenBy={() => null} />
      <ClipboardShortcutRows clipboardSettings={DEFAULT_CLIPBOARD_HISTORY.settings} onClipboardSettingsChange={() => {}} takenBy={() => null} />
    </div>
  );
}

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(() => new Promise<void>((resolve) => setTimeout(resolve, ms)));
const errors = () => [...document.querySelectorAll<HTMLElement>(".shortcut-control__error")].map((line) => line.textContent ?? "");
const restartButtons = () => [...document.querySelectorAll<HTMLButtonElement>(".shortcut-control__problem button")];
const host = document.getElementById("root")!;
let root: Root | null = null;

async function show(locale: string, running: typeof other, ready: () => boolean) {
  await act(async () => { root?.unmount(); });
  localStorage.setItem(LOCALE_STORAGE_KEY, locale);
  other = running;
  root = createRoot(host);
  await act(async () => { root!.render(<StrictMode><I18nProvider><Rows /></I18nProvider></StrictMode>); });
  for (let tries = 0; tries < 100 && !ready(); tries += 1) await wait(20);
}

try {
  const label = shortcutLabel(TRANSLATION_DEFAULTS.shortcut);
  await show("zh-CN", null, () => errors().length === 2);
  check(errors().length === 2 && errors().every((text) => !text.includes("HotKey")), "A taken translation or clipboard shortcut never shows the raw system error in the settings page");
  check(errors()[0].includes(label) && errors().every((text) => text.includes("别的程序或系统") && text.includes("查不出是哪个程序")), "With no other Fuyu running, both say another app or the system holds the keys and that Fuyu can't tell which");
  check(restartButtons().length === 0, "…and offer no restart, only to pick another combination");

  await show("zh-CN", "development", () => restartButtons().length === 2);
  check(errors().length === 2 && errors().every((text) => text.includes("开发版浮屿也开着") && !text.includes("HotKey")), "With a development build running, both rows say the development build took the keys first");
  check(restartButtons().every((button) => button.textContent === "重启浮屿"), "Each of them offers to restart Fuyu after quitting the other one");
  const problems = [...document.querySelectorAll<HTMLElement>(".shortcut-control__problem")];
  check(problems.every((line) => line.scrollWidth <= line.clientWidth + 1), "The message and its button wrap inside a narrow settings column");
  await act(async () => { restartButtons()[0].click(); });
  check(trayActions.some((sent) => (sent as { action?: string }).action === "restart"), "Restart Fuyu restarts the app the same way the tray menu does");

  await act(async () => { root?.unmount(); });
  localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
  root = createRoot(host);
  await act(async () => { root!.render(<StrictMode><I18nProvider><DuplicateConflictHarness /></I18nProvider></StrictMode>); });
  for (let tries = 0; tries < 100 && errors().length < 2; tries += 1) await wait(20);
  check(
    errors().some((line) => line.includes("翻译选中文字") && line.includes("AI Agent 审批卡片 · 到终端")),
    "ShortcutConflictsBanner lists an existing conflict between a saved user shortcut and an approval hotkey",
  );
  check(
    errors().some((line) => line.includes(shortcutLabel("Ctrl+Alt+E")) && line.includes("AI Agent 审批卡片 · 到终端")),
    "TranslationShortcutRows flags an already-saved shortcut that duplicates an approval hotkey",
  );

  await show("en", "release", () => restartButtons().length === 2);
  check(errors().every((text) => text.includes("installed Fuyu is also running") && !text.includes("HotKey")), "In English the development build names the installed Fuyu as the one holding the keys");
  check(restartButtons().every((button) => button.textContent === "Restart Fuyu"), "…and the button reads Restart Fuyu");

  results.textContent = `${messages.join("\n")}\nALL PASS`;
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  document.documentElement.dataset.testResult = "failed";
  console.error(error);
}
