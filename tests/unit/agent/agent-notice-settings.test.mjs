import assert from "node:assert/strict";
import test from "node:test";
import { DEFAULT_SETTINGS, normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";

test("agent notice settings default to the recommended set and fall back per field", () => {
  const notice = normalizeSettings({});
  assert.equal(notice.agentNoticeStyle, "status");
  assert.equal(notice.agentNoticeNotch, "band");
  assert.equal(notice.agentNoticeMessageLines, 6);
  assert.equal(notice.agentNoticeHoverLines, 24);
  assert.equal(notice.agentNoticeCommandLines, 3);
  assert.equal(notice.agentNoticeMarkdown, true);
  assert.equal(notice.agentNoticeMeta, "hover");
  assert.equal(notice.agentNoticeScrollbar, "auto");
  assert.equal(notice.agentNoticeYourTurnSeconds, 10);
  assert.equal(notice.agentNoticeFailedSeconds, 0);
  assert.equal(notice.agentNoticeHoverHold, true);
  assert.equal(notice.agentNoticeAfterHoverSeconds, 3);
  assert.equal(notice.agentNoticeHoverMaxSeconds, 120);
  assert.equal(notice.agentNoticeWidth, 480);
  assert.equal(notice.agentNoticeMaxHeight, 0);
  assert.equal(notice.agentNoticeResizable, true);
  assert.equal(notice.agentNoticeRememberSize, true);
  assert.equal(notice.agentNoticeRecentBar, true);
  assert.equal(notice.agentNoticeRecentLimit, 5);
  assert.equal(notice.agentNoticeClick, "window");
  assert.equal(notice.agentNoticeStack, "peek");
  assert.equal(notice.agentNoticeButtonOrder, "allowRight");
  assert.equal(notice.agentNoticeShortcuts, true);
  for (const [key, value] of Object.entries(notice)) {
    if (key.startsWith("agentNotice")) assert.equal(DEFAULT_SETTINGS[key], value, key);
  }
  const saved = normalizeSettings({
    agentAlertSeconds: 0,
    agentNoticeStyle: "wings",
    agentNoticeMessageLines: 0,
    agentNoticeHoverLines: 0,
    agentNoticeMarkdown: false,
    agentNoticeFailedSeconds: 10,
    agentNoticeAfterHoverSeconds: 5,
    agentNoticeHoverMaxSeconds: 0,
    agentNoticeWidth: 640,
    agentNoticeMaxHeight: 420,
    agentNoticeResizable: false,
    agentNoticeRememberSize: false,
    agentNoticeRecentBar: false,
    agentNoticeRecentLimit: 10,
    agentNoticeStack: "nope",
  });
  assert.equal(saved.agentAlertSeconds, 0);
  assert.equal(saved.agentNoticeStyle, "wings");
  assert.equal(saved.agentNoticeMessageLines, 0);
  assert.equal(saved.agentNoticeHoverLines, 0);
  assert.equal(saved.agentNoticeMarkdown, false);
  assert.equal(saved.agentNoticeFailedSeconds, 10);
  assert.equal(saved.agentNoticeAfterHoverSeconds, 5);
  assert.equal(saved.agentNoticeHoverMaxSeconds, 0);
  assert.equal(saved.agentNoticeWidth, 640);
  assert.equal(saved.agentNoticeMaxHeight, 420);
  assert.equal(saved.agentNoticeResizable, false);
  assert.equal(saved.agentNoticeRememberSize, false);
  assert.equal(saved.agentNoticeRecentBar, false);
  assert.equal(saved.agentNoticeRecentLimit, 10);
  assert.equal(saved.agentNoticeStack, "peek");

  const clamped = normalizeSettings({ agentNoticeWidth: 100, agentNoticeMaxHeight: 9999 });
  assert.equal(clamped.agentNoticeWidth, 360);
  assert.equal(clamped.agentNoticeMaxHeight, 840);
});

test("reset to default covers every notice item and leaves the alert switches alone", async () => {
  const { AGENT_NOTICE_KEYS, agentNoticeDefaults, isAgentNoticeDefault } = await import("../../../src/desktop/ui/features/agent-status/agentNoticeDefaults.ts");
  assert.deepEqual(Object.keys(DEFAULT_SETTINGS).filter((key) => key.startsWith("agentNotice") && !AGENT_NOTICE_KEYS.includes(key)), []);
  const changed = {
    ...DEFAULT_SETTINGS,
    agentNoticeStyle: "wings",
    agentNoticeWidth: 720,
    agentNoticeMaxHeight: 460,
    agentNoticeHoverMaxSeconds: 0,
    agentAlertStarted: "everyTurn",
    agentAlertSeconds: 30,
    agentAlertCompleted: false,
    agentRemindSeconds: 120,
  };
  assert.equal(isAgentNoticeDefault(changed), false);
  const reset = { ...changed, ...agentNoticeDefaults() };
  assert.equal(isAgentNoticeDefault(reset), true);
  assert.equal(reset.agentNoticeStyle, "status");
  assert.equal(reset.agentNoticeWidth, 480);
  assert.equal(reset.agentNoticeMaxHeight, 0);
  assert.equal(reset.agentNoticeHoverMaxSeconds, 120);
  assert.equal(reset.agentAlertStarted, "off");
  assert.equal(reset.agentAlertSeconds, DEFAULT_SETTINGS.agentAlertSeconds);
  assert.equal(reset.agentAlertCompleted, false);
  assert.equal(reset.agentRemindSeconds, 120);
});
