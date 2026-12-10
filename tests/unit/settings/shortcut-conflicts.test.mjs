import assert from "node:assert/strict";
import test from "node:test";
import { APPROVAL_HOTKEYS } from "../../../src/desktop/ui/features/agent-status/approvals/approvalShortcutText.ts";
import { NEXT_WAITING_KEYBINDING } from "../../../src/desktop/ui/features/agent-status/host/index.mjs";
import { OPEN_KEYBINDING as ASK_OPEN_KEYBINDING } from "../../../src/desktop/ui/features/ask/host/index.mjs";
import { DEFAULT_CLIPBOARD_SHORTCUT } from "../../../src/desktop/ui/features/clipboard/shortcut.ts";
import { DEFAULT_SHORTCUTS as SCREENSHOT_DEFAULTS, SHORTCUT_ACTIONS } from "../../../src/desktop/ui/features/screenshot/settings.ts";
import { openKeybindingFor } from "../../../src/desktop/ui/features/search/host/index.mjs";
import { OPEN_KEYBINDING as TEXT_ACTIONS_OPEN_KEYBINDING } from "../../../src/desktop/ui/features/text-actions/host/index.mjs";
import { DEFAULT_TIMER_SHORTCUT } from "../../../src/desktop/ui/features/timer/timerConfig.ts";
import { DEFAULT_SETTINGS as TRANSLATION_DEFAULTS } from "../../../src/desktop/ui/lib/ai-services/storage.ts";
import { DEFAULT_VOICE_SHORTCUT } from "../../../src/desktop/ui/features/voice-input/settings.ts";
import {
  DEFAULT_PAGE_DIGIT_MODIFIERS,
  DEFAULT_PAGE_NEXT_SHORTCUT,
  DEFAULT_PAGE_PREVIOUS_SHORTCUT,
} from "../../../src/desktop/ui/lib/settings/pageShortcuts.ts";
import { findShortcutConflicts, findShortcutOwner, findShortcutOwners, shortcutKey } from "../../../src/desktop/ui/lib/shortcut/conflicts.ts";

const owners = [
  { id: "window", label: "打开快捷翻译", shortcut: "Ctrl+Alt+Space" },
  { id: "selection", label: "翻译选中文字", shortcut: "Ctrl+Alt+T" },
  { id: "clipboard", label: "展开快捷键", shortcut: "Ctrl+Shift+W" },
];

test("shortcut keys ignore case, spacing and modifier order", () => {
  assert.equal(shortcutKey("ctrl + alt+t"), shortcutKey("Alt+Ctrl+T"));
  assert.equal(shortcutKey("Control+Shift+W"), shortcutKey("Ctrl+Shift+W"));
  assert.notEqual(shortcutKey("Ctrl+T"), shortcutKey("Ctrl+Alt+T"));
});

test("a shortcut held by another row names that row", () => {
  assert.equal(findShortcutOwner("Alt+Ctrl+T", owners, "clipboard"), "翻译选中文字");
});

test("a row keeping its own shortcut, an empty shortcut, or a free shortcut has no owner", () => {
  assert.equal(findShortcutOwner("Ctrl+Alt+T", owners, "selection"), null);
  assert.equal(findShortcutOwner("Ctrl+Alt+Q", owners, "selection"), null);
  assert.equal(findShortcutOwner("", owners, "selection"), null);
});

test("findShortcutOwners and findShortcutConflicts surface every duplicate across owners", () => {
  const duplicated = [
    ...owners,
    { id: "approval:terminal", label: "AI Agent 审批卡片 · 到终端", shortcut: "Alt+Ctrl+T", home: "agentApprovals" },
    { id: "empty", label: "未设置", shortcut: "" },
    { id: "selection", label: "翻译选中文字", shortcut: "Ctrl+Alt+T" },
  ];
  assert.deepEqual(
    findShortcutOwners("Ctrl+Alt+T", duplicated).map((owner) => owner.id),
    ["selection", "approval:terminal", "selection"],
  );
  const conflicts = findShortcutConflicts(duplicated);
  assert.equal(conflicts.length, 1);
  assert.equal(conflicts[0].shortcut, "Ctrl+Alt+T");
  assert.deepEqual(conflicts[0].owners.map((owner) => owner.id), ["selection", "approval:terminal"]);
});

test("built-in default shortcuts never collide with one another", () => {
  for (const platform of ["win32", "darwin"]) {
    const defaults = [
      { id: "window", label: "translation:window", shortcut: TRANSLATION_DEFAULTS.shortcut },
      { id: "selection", label: "translation:selection", shortcut: TRANSLATION_DEFAULTS.selectionShortcut },
      { id: "clipboard", label: "clipboard", shortcut: DEFAULT_CLIPBOARD_SHORTCUT },
      ...SHORTCUT_ACTIONS.flatMap((action) =>
        SCREENSHOT_DEFAULTS[action] ? [{ id: `screenshot:${action}`, label: `screenshot:${action}`, shortcut: SCREENSHOT_DEFAULTS[action] }] : [],
      ),
      { id: "voiceInput", label: "voiceInput", shortcut: DEFAULT_VOICE_SHORTCUT },
      { id: "timer", label: "timer", shortcut: DEFAULT_TIMER_SHORTCUT },
      { id: "next", label: "page:next", shortcut: DEFAULT_PAGE_NEXT_SHORTCUT },
      { id: "previous", label: "page:previous", shortcut: DEFAULT_PAGE_PREVIOUS_SHORTCUT },
      ...Array.from({ length: 9 }, (_, index) => ({
        id: `digit:${index + 1}`,
        label: `page:digit:${index + 1}`,
        shortcut: `${DEFAULT_PAGE_DIGIT_MODIFIERS}+${index + 1}`,
      })),
      { id: "plugin:agent-status/nextWaiting", label: "agent-status:nextWaiting", shortcut: NEXT_WAITING_KEYBINDING },
      { id: "plugin:ask/open", label: "ask:open", shortcut: ASK_OPEN_KEYBINDING },
      { id: "plugin:search/open", label: "search:open", shortcut: openKeybindingFor(platform) },
      { id: "plugin:text-actions/open", label: "text-actions:open", shortcut: TEXT_ACTIONS_OPEN_KEYBINDING },
      ...APPROVAL_HOTKEYS.map(({ action, shortcut }) => ({
        id: `approval:${action}`,
        label: `approval:${action}`,
        shortcut,
      })),
    ];
    assert.deepEqual(findShortcutConflicts(defaults), [], `default shortcuts conflicted on ${platform}`);
  }
});
