import assert from "node:assert/strict";
import test from "node:test";
import { chatUnread, firstUnreadSource } from "../../../src/desktop/ui/features/messages/feed/chatUnread.ts";
import { buildFeed, unreadTotal } from "../../../src/desktop/ui/features/messages/feed/feedModel.ts";
import { createEmptyImSnapshots } from "../../../src/desktop/ui/features/messages/im-sources/imSourcesState.ts";

const im = (patch = {}) => {
  const snapshots = createEmptyImSnapshots();
  for (const [id, items] of Object.entries(patch)) snapshots[id] = { ...snapshots[id], enabled: true, items };
  return snapshots;
};
const toast = (id, createdAt) => ({ id, kind: "toast", title: "Alice", body: "hi", createdAt });
const badge = (id, createdAt, unread) => ({ id, kind: "badge", title: "飞书", body: "", createdAt, unread });
const qqItem = (id, createdAt) => ({ id, title: "设计组", body: "看一下", createdAt });
const input = (patch = {}) => ({
  qq: { enabled: true, items: [] },
  wechat: { enabled: true, items: [], pending: false, lastAttentionAt: null },
  im: im(), handled: new Set(), ...patch,
});

test("every chat source adds up and the newest one is named", () => {
  const unread = chatUnread(input({
    qq: { enabled: true, items: [qqItem("q2", 40), qqItem("q1", 10)] },
    wechat: { enabled: true, items: [{ at: 50, message: null, reason: null }], pending: true, lastAttentionAt: 50 },
    im: im({ telegram: [toast("t1", 30)] }),
  }));
  assert.deepEqual(unread, { total: 4, counts: { qq: 2, wechat: 1, telegram: 1 }, latest: "wechat" });
});

test("what the message page marked read is left out, also when it was the newest", () => {
  const source = { qq: { enabled: true, items: [qqItem("q1", 10)] }, wechat: { enabled: true, items: [{ at: 50, message: null, reason: null }], pending: true, lastAttentionAt: 50 } };
  assert.deepEqual(chatUnread(input({ ...source, handled: new Set(["wechat:50"]) })), { total: 1, counts: { qq: 1 }, latest: "qq" });
  assert.deepEqual(chatUnread(input({ ...source, handled: new Set(["wechat:50", "qq:q1"]) })), { total: 0, counts: {}, latest: null });
});

test("the count matches the message page for the same messages", () => {
  const handled = new Set(["qq:q1", "telegram:t2"]);
  const qq = [qqItem("q2", 40), qqItem("q1", 10)];
  const wechat = { items: [{ at: 50, message: { chat: "c", contact: "小林", preview: "开会", unread: 7 }, reason: null }], pending: true, lastAttentionAt: 50 };
  const telegram = [toast("t2", 30), toast("t1", 20)];
  const page = buildFeed({ qq, wechat, mailboxes: [], im: { telegram }, handled, findOtp: () => null, now: 100, text: { wechat: "", newReminder: "", plainReason: () => "", flashBody: "", noSubject: "" } });
  const bar = chatUnread(input({ qq: { enabled: true, items: qq }, wechat: { enabled: true, ...wechat }, im: im({ telegram }), handled }));
  assert.equal(bar.total, unreadTotal(page));
});

test("a source that is off counts nothing", () => {
  const snapshots = im({ telegram: [toast("t1", 30)] });
  snapshots.telegram.enabled = false;
  assert.equal(chatUnread(input({
    qq: { enabled: false, items: [qqItem("q1", 10)] },
    wechat: { enabled: false, items: [], pending: true, lastAttentionAt: 5 },
    im: snapshots,
  })).total, 0);
});

test("a growing app badge counts its newest number once, and nothing after it is marked read", () => {
  const items = [badge("b2", 20, 6), badge("b1", 10, 5)];
  assert.equal(chatUnread(input({ im: im({ feishu: items }) })).total, 6);
  assert.deepEqual(chatUnread(input({ im: im({ feishu: items }), handled: new Set(["feishu:b2"]) })), { total: 0, counts: {}, latest: null });
});

test("WeChat that only flashed counts as one", () => {
  assert.equal(chatUnread(input({ wechat: { enabled: true, items: [], pending: true, lastAttentionAt: 60 } })).total, 1);
});

test("the button opens QQ first, then WeChat, then the other apps", () => {
  assert.equal(firstUnreadSource({ telegram: 1, wechat: 1, qq: 1 }), "qq");
  assert.equal(firstUnreadSource({ telegram: 1, wechat: 1 }), "wechat");
  assert.equal(firstUnreadSource({ line: 1, telegram: 1 }), "telegram");
  assert.equal(firstUnreadSource({}), null);
});
