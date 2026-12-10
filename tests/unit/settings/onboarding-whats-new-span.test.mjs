import assert from "node:assert/strict";
import test from "node:test";
import { resolveGuideSpan, settingsInSpan, spanTouches } from "../../../src/desktop/ui/windows/onboarding/whatsNewSpan.ts";

const releases = ["0.3.13", "0.3.14-beta.1", "0.3.14-beta.2", "0.3.14", "0.3.15-beta.1", "0.3.15-beta.2"].map((version) => ({ version }));
const versions = (span) => span.releases.map((entry) => entry.version);

test("an upgrade across several versions shows every release after the last one seen, newest first", () => {
  const span = resolveGuideSpan(releases, "0.3.14", "0.3.15-beta.2");
  assert.deepEqual(versions(span), ["0.3.15-beta.2", "0.3.15-beta.1"]);
  assert.equal(span.floor, "0.3.14");
});

test("a stable release in the span stands in for its own betas, whose notes it already merges", () => {
  const span = resolveGuideSpan(releases, "0.3.13", "0.3.15-beta.2");
  assert.deepEqual(versions(span), ["0.3.15-beta.2", "0.3.15-beta.1", "0.3.14"]);
});

test("without a known previous version only the release matching the app is shown", () => {
  const span = resolveGuideSpan(releases, null, "0.3.15-beta.1");
  assert.deepEqual(versions(span), ["0.3.15-beta.1"]);
  assert.equal(span.floor, "0.3.14");
});

test("an app newer than every bundled note falls back to the newest note, and a dev version below all of them to the newest too", () => {
  assert.deepEqual(versions(resolveGuideSpan(releases, "0.3.15-beta.1", "0.3.16")), ["0.3.15-beta.2"]);
  assert.deepEqual(versions(resolveGuideSpan(releases, null, "0.1.0")), ["0.3.15-beta.2"]);
});

test("a previous version that is not older than the shown release does not widen the span", () => {
  assert.deepEqual(versions(resolveGuideSpan(releases, "0.3.15-beta.2", "0.3.15-beta.2")), ["0.3.15-beta.2"]);
  assert.deepEqual(versions(resolveGuideSpan(releases, "not-a-version", "0.3.15-beta.2")), ["0.3.15-beta.2"]);
});

test("a long span is capped so the guide stays readable", () => {
  const many = Array.from({ length: 12 }, (_, idx) => ({ version: `0.2.${idx}` }));
  assert.equal(resolveGuideSpan(many, "0.1.0", "0.2.11", 6).releases.length, 6);
});

test("new settings are the ones added after the floor up to the current version; unreleased ones stay out", () => {
  const entries = [
    { since: "0.3.14", id: "a" },
    { since: "0.3.15-beta.1", id: "b" },
    { since: "0.3.15-beta.2", id: "c" },
    { since: "0.3.15-beta.3", id: "d" },
    { since: "next", id: "e" },
  ];
  assert.deepEqual(settingsInSpan(entries, "0.3.14", "0.3.15-beta.2").map((entry) => entry.id), ["b", "c"]);
  assert.deepEqual(settingsInSpan(entries, null, "0.3.15-beta.2").map((entry) => entry.id), ["c"]);
  assert.deepEqual(settingsInSpan(entries, "0.3.14", "dev"), []);
});

test("form and side-dock cards are offered only when the notes talk about them", () => {
  const item = (text) => ({ kind: "item", text });
  assert.deepEqual(spanTouches([item("侧边翼抽屉透出窗口：抽屉也能用液态玻璃"), item("日历同步说明原因")]), { forms: false, wings: true });
  assert.deepEqual(spanTouches([item("新形态：悬空药丸可以贴底")]), { forms: true, wings: false });
  assert.deepEqual(spanTouches([{ kind: "heading", text: "左右侧翼" }, item("修复：设置窗口发虚")]), { forms: false, wings: false });
});
