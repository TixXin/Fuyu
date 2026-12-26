import assert from "node:assert/strict";
import test from "node:test";
import { barIconsOnly, MAX_BAR_ICONS, nextBarIcons, NO_BAR_ICONS, splitBarIcons } from "../../../src/desktop/ui/features/messages/island/messageBarIcons.ts";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";

const sources = (icons) => icons.map((icon) => icon.source);
const arrive = (...names) => names.reduce((icons, source) => nextBarIcons(icons, { source }), NO_BAR_ICONS);

test("only someone who never chose gets icons on the taskbar and text elsewhere", () => {
  assert.equal(normalizeSettings({ opacity: 95 }).messageBarContent, "auto");
  assert.equal(normalizeSettings({ messageBarContent: "tiny" }).messageBarContent, "auto");
  assert.equal(normalizeSettings({ messageBarContent: "full" }).messageBarContent, "full");
  assert.deepEqual([barIconsOnly("auto", true), barIconsOnly("auto", false)], [true, false]);
  assert.deepEqual([barIconsOnly("full", true), barIconsOnly("icon", false)], [false, true]);
});

test("each app shows once, the latest first, until the preview goes away", () => {
  assert.deepEqual(sources(arrive("wechat", "qq", "wechat")), ["wechat", "qq"]);
  assert.equal(nextBarIcons(arrive("wechat"), null).length, 0);
});

test("another message from the same app changes nothing, and a plugin notice is not an app icon", () => {
  const icons = arrive("wechat");
  assert.equal(nextBarIcons(icons, { source: "wechat" }), icons);
  assert.equal(nextBarIcons(icons, { source: "plugin" }), icons);
});

test("apps past the limit are counted", () => {
  const { shown, more } = splitBarIcons(arrive("line", "telegram", "qqMail", "qq", "wechat"));
  assert.deepEqual(sources(shown), ["wechat", "qq", "qqMail"]);
  assert.equal(shown.length, MAX_BAR_ICONS);
  assert.equal(more, 2);
});
