import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { test } from "node:test";
import { editsTranscript } from "../../../scripts/mobile/fake-desktop/edits.mjs";
import { editsBigTranscript, HIDDEN_BIDI, HIDDEN_ZERO_WIDTH } from "../../../scripts/mobile/fake-desktop/editsBig.mjs";
import { pairTools } from "../../../src/mobile/src/ui/session/pairTools.ts";
import { buildTurns } from "../../../src/mobile/src/ui/session/turns.ts";
import { LEGACY_EDIT_ROUTES, SESSION_EDIT_FILE_ROUTE, SESSION_EDITS_ROUTE } from "../../../src/mobile/src/ui/session/editsRoutes.ts";
import { escapeHidden } from "../../../src/mobile/src/ui/session/editsPath.ts";
import { scopeSegmentColors } from "../../../src/mobile/src/ui/session/editsScopeStyle.ts";
import { collectSessionEdits, defaultEditScope, entryEdits, shouldShowEditsEntry } from "../../../src/mobile/src/ui/session/sessionEdits.ts";
import { dark, light } from "../../../src/mobile/src/theme/tokens.ts";

let seq = 0;
const message = (role, blocks) => {
  seq += 1;
  return { id: `e${seq}`, seq, role, blocks, timestamp: 1_000 * seq };
};
const user = (text) => message("user", [{ kind: "text", text }]);
const edit = (path) => ({ kind: "tool", name: "Edit", edit: { path, oldText: "a", newText: "b" } });
const said = (...blocks) => message("assistant", blocks);
const pageDefault = (messages) => {
  const last = collectSessionEdits(messages, "last", false);
  const all = collectSessionEdits(messages, "all", false);
  const scope = defaultEditScope(last, all);
  return { scope, count: (scope === "last" ? last : all).files.length };
};

test("the header number is the file count of the range the page opens on", () => {
  const messages = [user("one"), said(edit("/a/1.ts"), edit("/a/2.ts"), edit("/a/3.ts"), edit("/a/4.ts")), user("two"), said(edit("/a/1.ts"), edit("/a/2.ts"), edit("/a/5.ts"))];
  const entry = entryEdits(messages);
  assert.equal(collectSessionEdits(messages, "all", false).files.length, 5);
  assert.equal(entry.scope, "last");
  assert.equal(entry.edits.files.length, 3);
  assert.deepEqual({ scope: entry.scope, count: entry.edits.files.length }, pageDefault(messages));
});

test("when the last round has no edits both sides count the whole loaded chat", () => {
  const messages = [user("one"), said(edit("/a/1.ts"), edit("/a/2.ts")), user("two"), said({ kind: "text", text: "just talk" })];
  const entry = entryEdits(messages);
  assert.equal(entry.scope, "all");
  assert.equal(entry.edits.files.length, 2);
  assert.deepEqual({ scope: entry.scope, count: entry.edits.files.length }, pageDefault(messages));
});

test("no edits means no entry, and the switch off means nothing is computed", () => {
  const messages = [user("one"), said({ kind: "text", text: "hi" })];
  assert.equal(shouldShowEditsEntry(entryEdits(messages).edits, true), false);
  assert.equal(entryEdits(messages, false), null);
  assert.equal(entryEdits(null).edits.files.length, 0);
});

const parse = (color) => {
  const hex = /^#([0-9a-f]{6})$/i.exec(color);
  if (hex) return { rgb: [0, 2, 4].map((at) => parseInt(hex[1].slice(at, at + 2), 16)), alpha: 1 };
  const rgba = /^rgba?\(([^)]+)\)$/.exec(color).at(1).split(",").map(Number);
  return { rgb: rgba.slice(0, 3), alpha: rgba[3] ?? 1 };
};
const flatten = (color, under) => {
  const { rgb, alpha } = parse(color);
  return rgb.map((value, index) => value * alpha + under[index] * (1 - alpha));
};
const luminance = (rgb) => {
  const [r, g, b] = rgb.map((value) => {
    const unit = value / 255;
    return unit <= 0.03928 ? unit / 12.92 : ((unit + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a, b) => (Math.max(luminance(a), luminance(b)) + 0.05) / (Math.min(luminance(a), luminance(b)) + 0.05);

test("both range segments read at 4.5:1 and keep a 3:1 border in light and dark, selected or not", () => {
  for (const palette of [light, dark]) {
    for (const selected of [true, false]) {
      const look = scopeSegmentColors(palette, selected);
      const under = flatten(look.backgroundColor, parse(palette.background).rgb);
      const text = flatten(look.color, under);
      assert.ok(ratio(text, under) >= 4.5, `${palette.scheme} ${selected ? "selected" : "unselected"}: ${ratio(text, under).toFixed(2)}`);
    }
  }
  for (const palette of [light, dark]) {
    for (const selected of [true, false]) {
      const border = flatten(scopeSegmentColors(palette, selected).borderColor, parse(palette.background).rgb);
      const background = parse(palette.background).rgb;
      assert.ok(ratio(border, background) >= 3, `${palette.scheme} ${selected ? "selected" : "unselected"} border: ${ratio(border, background).toFixed(2)}`);
    }
  }
  assert.notEqual(scopeSegmentColors(dark, true).backgroundColor, scopeSegmentColors(dark, false).backgroundColor);
});

test("the old route names stay as redirects to the renamed screens", () => {
  assert.equal(SESSION_EDITS_ROUTE, "/session-edits");
  assert.equal(SESSION_EDIT_FILE_ROUTE, "/session-edit-file");
  assert.deepEqual(LEGACY_EDIT_ROUTES, { "/session-changes": "/session-edits", "/session-diff": "/session-edit-file" });
  const app = new URL("../../../src/mobile/app/", import.meta.url);
  for (const route of [...Object.keys(LEGACY_EDIT_ROUTES), ...Object.values(LEGACY_EDIT_ROUTES)]) {
    assert.ok(existsSync(new URL(`${route.slice(1)}.tsx`, app)), route);
  }
});

test("the fake desktop's edits scenario shows 3 files on the card and the header, and 4 in the whole chat", () => {
  const messages = editsTranscript(Date.now());
  const entry = entryEdits(messages);
  assert.equal(collectSessionEdits(messages, "all", false).files.length, 4);
  assert.deepEqual([entry.scope, entry.edits.files.length], ["last", 3]);
  const card = buildTurns(pairTools(messages), false).filter((row) => row.kind === "changes").at(-1);
  assert.deepEqual(card.files.map((file) => file.path), entry.edits.files.map((file) => file.path));
  assert.deepEqual(card.files.map((file) => [file.added, file.removed]), entry.edits.files.map((file) => [file.added, file.removed]));
});

test("the fake desktop's heavy edits session has a 50-edit file, two long paths and a one-file last round", () => {
  const messages = editsBigTranscript(Date.now());
  const all = collectSessionEdits(messages, "all", true);
  const big = all.files.find((file) => file.name === "big.rs");
  assert.deepEqual([big.editCount, big.edits.length, big.moreEdits], [55, 50, true]);
  assert.ok(big.edits.every((item) => item.lines.length === 400 || item.lines.length === 800));
  assert.deepEqual(all.files.filter((file) => file.path.length === 1024).map((file) => file.name), ["safe.ts", "evil.sh"]);
  const entry = entryEdits(messages);
  assert.deepEqual([entry.scope, entry.edits.files.length, all.files.length], ["last", 1, 7]);
  const hidden = all.files.filter((file) => file.path === HIDDEN_ZERO_WIDTH || file.path === HIDDEN_BIDI);
  assert.deepEqual(hidden.map((file) => escapeHidden(file.name)), ["zero\u27e6U+200B\u27e7width.rs", "evil\u27e6U+202E\u27e7txt.rs"]);
});
