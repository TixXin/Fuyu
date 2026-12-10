import assert from "node:assert/strict";
import test from "node:test";
import { APPROVAL_HOTKEYS, ariaShortcut, shortcutKey, shortcutModifiers, shortcutTitle } from "../../../src/desktop/ui/features/agent-status/approvals/approvalShortcutText.ts";

test("approval shortcuts use Ctrl+Alt+Y / N / E and format cleanly per platform", () => {
  assert.deepEqual(APPROVAL_HOTKEYS, [
    { action: "allow", shortcut: "Ctrl+Alt+Y" },
    { action: "deny", shortcut: "Ctrl+Alt+N" },
    { action: "terminal", shortcut: "Ctrl+Alt+E" },
  ]);
  assert.equal(shortcutKey("Ctrl+Alt+Y"), "Y");
  assert.equal(shortcutModifiers("Ctrl+Alt+Y", true), "⌃⌥");
  assert.equal(shortcutModifiers("Ctrl+Alt+Y", false), "Ctrl+Alt+");
  assert.equal(shortcutTitle("Ctrl+Alt+E", true), "⌃⌥E");
  assert.equal(shortcutTitle("Ctrl+Alt+E", false), "Ctrl+Alt+E");
  assert.equal(shortcutModifiers("Y", true), "");
});

test("screen readers get the standard key names", () => {
  assert.equal(ariaShortcut("Ctrl+Alt+Y"), "Control+Alt+Y");
  assert.equal(ariaShortcut("Shift+Win+V"), "Shift+Meta+V");
  assert.equal(ariaShortcut(undefined), undefined);
});
