import assert from "node:assert/strict";
import test from "node:test";
import { addBannerMessage, bannerClock, bannerKey } from "../../../src/desktop/ui/features/messages/banner/bannerMessages.ts";
import { bannerLifecycleReducer, initialBannerLifecycle } from "../../../src/desktop/ui/features/messages/banner/bannerLifecycle.ts";
import { bannerShellStyle, resolveBannerMotion } from "../../../src/desktop/ui/lib/theme/bannerMotion.ts";
import { ISLAND_MOTIONS, islandMotionTiming } from "../../../src/desktop/ui/lib/theme/islandMotion.ts";
import { MOTION_BASE_MS, MOTION_FAST_MS } from "../../../src/desktop/ui/lib/theme/motionTokens.ts";

const message = (source, receivedAt, title = "小林") => ({ source, title, body: "下午一起开会吗？", receivedAt, durationMs: 5_000, actions: [] });

test("a banner starts with the first message and groups the ones that follow", () => {
  const first = addBannerMessage(null, message("qq", 100));
  assert.equal(first.more, 0);
  assert.equal(first.message.receivedAt, 100);

  const second = addBannerMessage(first, message("qqMail", 200, "项目组"));
  assert.equal(second.more, 1);
  assert.equal(second.message.source, "qqMail");
  assert.ok(second.version > first.version);

  const third = addBannerMessage(second, message("plugin", 300, "构建完成"));
  assert.equal(third.more, 2);
  assert.equal(third.message.title, "构建完成");
});

test("the same arrival seen again leaves the banner as it is", () => {
  const banner = addBannerMessage(null, message("qq", 100));
  assert.equal(addBannerMessage(banner, message("qq", 100)), banner);
  const withOtp = addBannerMessage(banner, { ...message("qq", 100), actions: [{ id: "copy-otp:356407", title: "复制 356407" }] });
  assert.equal(withOtp.more, banner.more);
  assert.equal(withOtp.version, banner.version);
  assert.equal(withOtp.message.actions[0]?.id, "copy-otp:356407");
  assert.equal(bannerKey(message("qq", 100)), bannerKey(message("qq", 100, "别人")));
  assert.notEqual(bannerKey(message("qq", 100)), bannerKey(message("qqMail", 100)));
});

test("the arrival time reads as a 24-hour clock", () => {
  assert.equal(bannerClock(new Date(2026, 10, 9, 9, 5).getTime()), "09:05");
  assert.equal(bannerClock(new Date(2026, 10, 9, 23, 41).getTime()), "23:41");
});

test("upgrading a taskbar-flash banner to a real toast via replacedId updates the card without inflating more", () => {
  const flash = {
    source: "telegram",
    id: "telegram:flash:1000",
    kind: "flash",
    title: "Telegram",
    body: "",
    receivedAt: 1000,
    durationMs: 5_000,
    actions: [],
  };
  const first = addBannerMessage(null, flash);
  assert.equal(first.more, 0);

  const toast = {
    source: "telegram",
    id: "telegram:toast:42:9",
    replacedId: "telegram:flash:1000",
    kind: "toast",
    title: "Alice",
    body: "验证码 482910",
    receivedAt: 1300,
    durationMs: 5_000,
    actions: [{ id: "copy-otp:482910", title: "复制 482910" }],
  };
  const upgraded = addBannerMessage(first, toast);
  assert.equal(upgraded.more, 0);
  assert.equal(upgraded.message.title, "Alice");
  assert.ok(upgraded.version > first.version);

  const withOther = addBannerMessage(first, message("qq", 1100));
  assert.equal(withOther.more, 1);
  const upgradedAfterOther = addBannerMessage(withOther, toast);
  assert.equal(upgradedAfterOther.more, 1);
});

test("banner motion follows each IslandMotion preset and falls back to fade for none or reduced motion", () => {
  for (const preset of ISLAND_MOTIONS) {
    const plan = resolveBannerMotion(preset, false);
    if (preset === "none") {
      assert.equal(plan.mode, "fade");
      assert.equal(plan.shell, null);
      assert.equal(plan.bulgeMs, 0);
      assert.equal(plan.enterMs, MOTION_BASE_MS);
      assert.equal(plan.exitMs, MOTION_FAST_MS);
      assert.equal(bannerShellStyle(plan, "bulge"), null);
    } else {
      const open = islandMotionTiming(preset, "open");
      const close = islandMotionTiming(preset, "close");
      assert.equal(plan.mode, "linked", preset);
      assert.ok(plan.shell !== null, preset);
      assert.equal(plan.shell.bulge.heightEase, open.heightEase, preset);
      assert.equal(plan.shell.bulge.widthEase, open.widthEase, preset);
      assert.equal(plan.shell.settle.heightEase, close.heightEase, preset);
      assert.ok(plan.bulgeMs > 0 && plan.enterMs > plan.bulgeMs && plan.exitMs > 0, preset);
      const bulge = bannerShellStyle(plan, "bulge");
      assert.ok(bulge?.className.includes("stage--banner-bulge"), preset);
      assert.equal(bulge?.vars["--island-banner-bulge-y"], "10px", preset);
      assert.equal(bannerShellStyle(plan, "idle"), null, preset);
    }
    const reduced = resolveBannerMotion(preset, true, "bouncy", 0.5);
    assert.equal(reduced.mode, "fade", `${preset} reduced`);
    assert.equal(reduced.shell, null, `${preset} reduced shell`);
    assert.equal(reduced.enterMs, MOTION_BASE_MS);
    assert.equal(reduced.exitMs, MOTION_FAST_MS);
  }
  const fast = resolveBannerMotion("fast", false);
  const unified = resolveBannerMotion("unified", false);
  const slow = resolveBannerMotion("unified", false, "regular", 0.5);
  const quick = resolveBannerMotion("unified", false, "regular", 2);
  assert.ok(fast.enterMs < unified.enterMs && fast.exitMs < unified.exitMs);
  assert.ok(slow.enterMs > unified.enterMs && quick.enterMs < unified.enterMs);
});

test("banner lifecycle keeps one enter animation on burst arrivals, interrupts closing on new arrival, and clears on disable", () => {
  let state = initialBannerLifecycle();
  state = bannerLifecycleReducer(state, { type: "receive", message: message("qq", 100), motionMode: "linked" });
  assert.equal(state.phase, "entering");
  assert.equal(state.shellPhase, "bulge");
  assert.equal(state.instance, 1);

  state = bannerLifecycleReducer(state, { type: "receive", message: message("qqMail", 200, "项目组"), motionMode: "linked" });
  assert.equal(state.phase, "entering");
  assert.equal(state.instance, 1);
  assert.equal(state.banner?.more, 1);

  state = bannerLifecycleReducer(state, { type: "enterDone", instance: 1 });
  assert.equal(state.phase, "open");

  state = bannerLifecycleReducer(state, { type: "close" });
  assert.equal(state.phase, "closing");
  assert.equal(state.shellPhase, "settle");
  assert.equal(bannerLifecycleReducer(state, { type: "close" }), state);

  state = bannerLifecycleReducer(state, { type: "receive", message: message("wechat", 300, "微信"), motionMode: "linked" });
  assert.equal(state.phase, "entering");
  assert.equal(state.shellPhase, "bulge");
  assert.equal(state.instance, 2);
  assert.equal(state.banner?.more, 0);

  assert.equal(bannerLifecycleReducer(state, { type: "closeDone", instance: 1 }), state);
  assert.equal(bannerLifecycleReducer(state, { type: "enterDone", instance: 1 }), state);

  state = bannerLifecycleReducer(state, { type: "disable" });
  assert.equal(state.banner, null);
  assert.equal(state.phase, null);
  assert.equal(state.shellPhase, "idle");
  assert.equal(state.seenKey, bannerKey(message("wechat", 300, "微信")));

  state = bannerLifecycleReducer(state, { type: "receive", message: message("qq", 400), motionMode: "fade" });
  assert.equal(state.shellPhase, "idle");
  assert.equal(state.phase, "entering");
});
