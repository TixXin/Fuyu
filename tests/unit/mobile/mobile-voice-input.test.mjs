import assert from "node:assert/strict";
import test from "node:test";
import { voiceCardMaxHeight } from "../../../src/mobile/src/ui/session/voiceText.ts";
import {
  classifyVoiceError,
  composeTranscript,
  createVoiceState,
  defaultVoiceLocale,
  HOLD_THRESHOLD_MS,
  insertTranscriptAtSelection,
  MAX_VOICE_DURATION_MS,
  normalizeVolume,
  pickRecognitionMode,
  reduceVoice,
  SLIDE_CANCEL_PX,
  toggleVoiceLocale,
  voiceButtonLabelKind,
} from "../../../src/mobile/src/ui/session/voiceMachine.ts";

function step(state, event) {
  return reduceVoice(state, event);
}

test("hold-to-talk: hold past threshold, receive late final result after release, and commit on end", () => {
  let s = createVoiceState("zh-CN");
  let res = step(s, { type: "PRESS_IN", now: 1000 });
  s = res.state;
  assert.equal(s.phase, "requesting");
  assert.equal(s.mode, "hold");
  assert.deepEqual(res.effects, [{ type: "requestAccess", runId: 1, locale: "zh-CN" }]);

  res = step(s, { type: "ACCESS_GRANTED", runId: 1, onDevice: true });
  s = res.state;
  assert.equal(s.phase, "listening");
  assert.equal(voiceButtonLabelKind(s), "listeningHold");
  assert.equal(res.effects.some((e) => e.type === "startRecognition" && e.onDevice === true), true);
  assert.equal(res.effects.some((e) => e.type === "announce" && e.kind === "started"), true);

  s = step(s, { type: "RESULT", runId: 1, transcript: "帮我看一下", isFinal: false }).state;
  assert.equal(composeTranscript(s.finalSegments, s.interimText), "帮我看一下");

  res = step(s, { type: "PRESS_OUT", now: 1000 + HOLD_THRESHOLD_MS + 400 });
  s = res.state;
  assert.equal(s.phase, "processing");
  assert.equal(voiceButtonLabelKind(s), "processing");
  assert.equal(res.effects.some((e) => e.type === "stopRecognition" && e.runId === 1), true);
  assert.equal(res.effects.some((e) => e.type === "commitText"), false);

  s = step(s, { type: "RESULT", runId: 1, transcript: "帮我看一下测试为什么挂了", isFinal: true }).state;
  assert.equal(s.phase, "processing");

  res = step(s, { type: "END", runId: 1 });
  s = res.state;
  assert.equal(s.phase, "idle");
  assert.equal(s.committedText, "帮我看一下测试为什么挂了");
  assert.equal(res.effects.some((e) => e.type === "commitText" && e.text === "帮我看一下测试为什么挂了"), true);
  assert.equal(res.effects.some((e) => e.type === "announce" && e.kind === "stopped"), true);

  const stale = step(s, { type: "RESULT", runId: 1, transcript: "迟到的重复", isFinal: true });
  assert.equal(stale.effects.length, 0);
});

test("slide up cancels recognition and discards text, while sliding back disarms cancel", () => {
  let s = createVoiceState("zh-CN");
  s = step(s, { type: "PRESS_IN", now: 100 }).state;
  s = step(s, { type: "ACCESS_GRANTED", runId: 1, onDevice: true }).state;
  s = step(s, { type: "RESULT", runId: 1, transcript: "说错了取消", isFinal: false }).state;

  let res = step(s, { type: "SLIDE_MOVE", dy: -SLIDE_CANCEL_PX });
  s = res.state;
  assert.equal(s.cancelArmed, true);
  assert.equal(voiceButtonLabelKind(s), "listeningCancel");
  assert.equal(res.effects.some((e) => e.type === "haptic" && e.kind === "cancel"), true);

  res = step(s, { type: "SLIDE_MOVE", dy: -10 });
  s = res.state;
  assert.equal(s.cancelArmed, false);
  assert.equal(voiceButtonLabelKind(s), "listeningHold");

  s = step(s, { type: "SLIDE_MOVE", dy: -(SLIDE_CANCEL_PX + 20) }).state;
  res = step(s, { type: "PRESS_OUT", now: 900 });
  s = res.state;
  assert.equal(s.phase, "cancelled");
  assert.equal(res.effects.some((e) => e.type === "abortRecognition" && e.runId === 1), true);
  assert.equal(res.effects.some((e) => e.type === "commitText"), false);
  assert.equal(res.effects.some((e) => e.type === "announce" && e.kind === "cancelled"), true);

  const late = step(s, { type: "RESULT", runId: 1, transcript: "说错了取消", isFinal: true });
  assert.equal(late.effects.length, 0);
  const lateEnd = step(late.state, { type: "END", runId: 1 });
  assert.equal(lateEnd.effects.length, 0);
});

test("quick tap switches hold gesture into tap mode, and second tap stops; screen reader starts in tap mode", () => {
  let s = createVoiceState("en-US");
  s = step(s, { type: "PRESS_IN", now: 1000 }).state;
  s = step(s, { type: "ACCESS_GRANTED", runId: 1, onDevice: false }).state;

  let res = step(s, { type: "PRESS_OUT", now: 1000 + HOLD_THRESHOLD_MS - 120 });
  s = res.state;
  assert.equal(s.phase, "listening");
  assert.equal(s.mode, "tap");
  assert.equal(voiceButtonLabelKind(s), "listeningTap");
  assert.equal(res.effects.length, 0);

  s = step(s, { type: "RESULT", runId: 1, transcript: "run the tests", isFinal: true }).state;
  res = step(s, { type: "PRESS_IN", now: 3000 });
  s = res.state;
  assert.equal(s.phase, "processing");
  assert.equal(res.effects.some((e) => e.type === "stopRecognition"), true);

  res = step(s, { type: "PROCESSING_TIMEOUT", runId: 1 });
  s = res.state;
  assert.equal(s.phase, "idle");
  assert.equal(res.effects.some((e) => e.type === "commitText" && e.text === "run the tests"), true);

  let sr = createVoiceState("zh-CN");
  sr = step(sr, { type: "TAP_TOGGLE", now: 5000 }).state;
  assert.equal(sr.mode, "tap");
  sr = step(sr, { type: "ACCESS_GRANTED", runId: 1, onDevice: true }).state;
  assert.equal(sr.phase, "listening");
  assert.equal(sr.mode, "tap");
  res = step(sr, { type: "TAP_TOGGLE", now: 6000 });
  assert.equal(res.state.phase, "processing");

  let perm = createVoiceState("zh-CN");
  perm = step(perm, { type: "PRESS_IN", now: 100 }).state;
  perm = step(perm, { type: "PRESS_OUT", now: 200 }).state;
  assert.equal(perm.phase, "requesting");
  assert.equal(perm.releasedWhileRequesting, true);
  perm = step(perm, { type: "ACCESS_GRANTED", runId: 1, onDevice: true }).state;
  assert.equal(perm.phase, "listening");
  assert.equal(perm.mode, "tap");
});

test("deduplicates repeated and cumulative final speech results without duplicating text", () => {
  let s = createVoiceState("zh-CN");
  s = step(s, { type: "TAP_TOGGLE", now: 100 }).state;
  s = step(s, { type: "ACCESS_GRANTED", runId: 1, onDevice: true }).state;

  s = step(s, { type: "RESULT", runId: 1, transcript: "把首页", isFinal: false }).state;
  s = step(s, { type: "RESULT", runId: 1, transcript: "把首页的", isFinal: true }).state;
  s = step(s, { type: "RESULT", runId: 1, transcript: "把首页的", isFinal: true }).state;
  s = step(s, { type: "RESULT", runId: 1, transcript: "把首页的按钮改大一点", isFinal: true }).state;
  s = step(s, { type: "RESULT", runId: 1, transcript: "改大一点", isFinal: true }).state;
  s = step(s, { type: "RESULT", runId: 1, transcript: "再跑一下测试", isFinal: true }).state;

  assert.equal(composeTranscript(s.finalSegments, s.interimText), "把首页的按钮改大一点再跑一下测试");

  const end = step(s, { type: "END", runId: 1 });
  assert.equal(end.effects.some((e) => e.type === "commitText" && e.text === "把首页的按钮改大一点再跑一下测试"), true);
});

test("interrupt and duration limit preserve already recognized text into the input box", () => {
  let s = createVoiceState("zh-CN");
  s = step(s, { type: "TAP_TOGGLE", now: 100 }).state;
  s = step(s, { type: "ACCESS_GRANTED", runId: 1, onDevice: true }).state;
  s = step(s, { type: "RESULT", runId: 1, transcript: "先把这一段保留", isFinal: false }).state;

  const interrupted = step(s, { type: "INTERRUPT" });
  assert.equal(interrupted.state.phase, "error");
  assert.equal(interrupted.state.error, "interrupted");
  assert.equal(interrupted.state.preservedText, "先把这一段保留");
  assert.equal(interrupted.effects.some((e) => e.type === "abortRecognition" && e.runId === 1), true);
  assert.equal(interrupted.effects.some((e) => e.type === "commitText" && e.text === "先把这一段保留"), true);

  let s2 = createVoiceState("zh-CN");
  s2 = step(s2, { type: "TAP_TOGGLE", now: 100 }).state;
  s2 = step(s2, { type: "ACCESS_GRANTED", runId: 1, onDevice: true }).state;
  s2 = step(s2, { type: "RESULT", runId: 1, transcript: "说了很多内容", isFinal: true }).state;

  const limited = step(s2, { type: "DURATION_LIMIT", runId: 1 });
  assert.equal(limited.state.phase, "error");
  assert.equal(limited.state.error, "limit");
  assert.equal(limited.state.preservedText, "说了很多内容");
  assert.equal(limited.effects.some((e) => e.type === "commitText" && e.text === "说了很多内容"), true);

  let empty = createVoiceState("zh-CN");
  empty = step(empty, { type: "TAP_TOGGLE", now: 100 }).state;
  empty = step(empty, { type: "ACCESS_GRANTED", runId: 1, onDevice: true }).state;
  const emptyEnd = step(empty, { type: "END", runId: 1 });
  assert.equal(emptyEnd.state.phase, "error");
  assert.equal(emptyEnd.state.error, "no-speech");
  assert.equal(emptyEnd.effects.some((e) => e.type === "commitText"), false);
});

test("leaving session or switching sessions aborts recognition and ignores late results", () => {
  let s = createVoiceState("zh-CN");
  s = step(s, { type: "TAP_TOGGLE", now: 100 }).state;
  s = step(s, { type: "ACCESS_GRANTED", runId: 1, onDevice: true }).state;
  s = step(s, { type: "RESULT", runId: 1, transcript: "旧会话里的话", isFinal: false }).state;

  const left = step(s, { type: "LEAVE" });
  assert.equal(left.state.phase, "idle");
  assert.equal(left.effects.some((e) => e.type === "abortRecognition" && e.runId === 1), true);
  assert.equal(left.effects.some((e) => e.type === "commitText"), false);

  const lateResult = step(left.state, { type: "RESULT", runId: 1, transcript: "旧会话里的话", isFinal: true });
  assert.equal(lateResult.effects.length, 0);

  let req = createVoiceState("zh-CN");
  req = step(req, { type: "PRESS_IN", now: 100 }).state;
  const leftReq = step(req, { type: "LEAVE" });
  assert.equal(leftReq.state.phase, "idle");
  const lateGrant = step(leftReq.state, { type: "ACCESS_GRANTED", runId: 1, onDevice: true });
  assert.equal(lateGrant.state.phase, "idle");
  assert.equal(lateGrant.effects.length, 0);
});

test("inserts transcript at cursor or end while preserving existing input text", () => {
  assert.deepEqual(insertTranscriptAtSelection("", null, "你好世界"), { text: "你好世界", cursor: 4 });
  assert.deepEqual(insertTranscriptAtSelection("先看日志", null, "再修测试"), { text: "先看日志再修测试", cursor: 8 });
  assert.deepEqual(insertTranscriptAtSelection("hello", null, "world"), { text: "hello world", cursor: 11 });
  assert.deepEqual(insertTranscriptAtSelection("hello there", { start: 5, end: 5 }, "world"), { text: "hello world there", cursor: 11 });
  assert.deepEqual(insertTranscriptAtSelection("前面后面", { start: 2, end: 2 }, "中间"), { text: "前面中间后面", cursor: 4 });
  assert.deepEqual(insertTranscriptAtSelection("replace me now", { start: 8, end: 10 }, "this"), { text: "replace this now", cursor: 12 });
  assert.deepEqual(insertTranscriptAtSelection("保留原文", { start: 2, end: 2 }, "   "), { text: "保留原文", cursor: 2 });
});

test("language switching, on-device preference, error classification, and volume normalization", () => {
  assert.equal(defaultVoiceLocale("zh"), "zh-CN");
  assert.equal(defaultVoiceLocale("en"), "en-US");
  assert.equal(toggleVoiceLocale("zh-CN"), "en-US");
  assert.equal(toggleVoiceLocale("en-US"), "zh-CN");

  assert.equal(pickRecognitionMode({ supportsOnDevice: true, installedLocales: ["zh-CN", "en-US"], locale: "zh-CN" }), "on-device");
  assert.equal(pickRecognitionMode({ supportsOnDevice: true, installedLocales: ["zh_Hans_CN"], locale: "zh-CN" }), "on-device");
  assert.equal(pickRecognitionMode({ supportsOnDevice: true, installedLocales: ["en-US"], locale: "zh-CN" }), "cloud");
  assert.equal(pickRecognitionMode({ supportsOnDevice: false, installedLocales: ["zh-CN"], locale: "zh-CN" }), "cloud");

  assert.equal(classifyVoiceError("not-allowed"), "permission");
  assert.equal(classifyVoiceError("service-not-allowed"), "no-service");
  assert.equal(classifyVoiceError("language-not-supported"), "language");
  assert.equal(classifyVoiceError("network"), "network");
  assert.equal(classifyVoiceError("interrupted"), "interrupted");
  assert.equal(classifyVoiceError("audio-capture"), "interrupted");
  assert.equal(classifyVoiceError("no-speech"), "no-speech");
  assert.equal(classifyVoiceError("speech-timeout", "", 5_000), "no-speech");
  assert.equal(classifyVoiceError("speech-timeout", "", MAX_VOICE_DURATION_MS), "limit");
  assert.equal(classifyVoiceError("busy"), "busy");

  assert.equal(normalizeVolume(-2), 0);
  assert.equal(normalizeVolume(10), 1);
  assert.equal(normalizeVolume(4), 0.5);
  assert.equal(normalizeVolume(Number.NaN), 0);
});

test("L-57: voice card max height stays bounded to leave room for messages and composer under large fonts", () => {
  assert.equal(voiceCardMaxHeight(874), 260);
  assert.equal(voiceCardMaxHeight(667), 227);
  assert.equal(voiceCardMaxHeight(420), 160);
  assert.equal(voiceCardMaxHeight(0), 240);
  assert.equal(voiceCardMaxHeight(Number.NaN), 240);
  assert.ok(voiceCardMaxHeight(874) < 874 * 0.4);
  assert.ok(voiceCardMaxHeight(667) < 667 * 0.4);
});
