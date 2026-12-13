import assert from "node:assert/strict";
import { test } from "node:test";
import { canRefresh, DEFAULT_STALE_MS, freshness, overflow } from "../../../src/mobile/src/core/surfaceFreshness.ts";
import { iconFor } from "../../../src/mobile/src/core/surfaceIcons.ts";
import { readCard, readSurfaces } from "../../../src/mobile/src/core/surfaces.ts";
import { readViewDocument, resolveViewText } from "../../../src/mobile/src/core/viewProtocol.ts";

test("a card turns stale after its own limit, or after ten minutes when it declares none", () => {
  assert.equal(freshness(null, undefined, 1000), null);
  assert.deepEqual(freshness(1000, undefined, 1000 + DEFAULT_STALE_MS), { at: 1000, stale: false });
  assert.deepEqual(freshness(1000, undefined, 1001 + DEFAULT_STALE_MS), { at: 1000, stale: true });
  assert.deepEqual(freshness(1000, 30_000, 31_001), { at: 1000, stale: true });
  assert.equal(freshness(1000, 30_000, 20_000).stale, false);
});

test("pull to refresh only calls surfaces that offer refresh, and more than five items overflow", () => {
  assert.equal(canRefresh([{ name: "list" }, { name: "refresh" }]), true);
  assert.equal(canRefresh([{ name: "list" }]), false);
  assert.equal(overflow(5), 0);
  assert.equal(overflow(12), 7);
});

test("plugin icon names map to the fixed icon table and unknown names fall back", () => {
  assert.equal(iconFor("sun-medium"), "sun");
  assert.equal(iconFor("cloud-sun"), "cloud");
  assert.equal(iconFor("snowflake"), "cloud");
  assert.equal(iconFor("folder-open"), "folder");
  assert.equal(iconFor("music"), "music");
  assert.equal(iconFor("rocket"), "box");
  assert.equal(iconFor("rocket", "right"), "right");
  assert.equal(iconFor(undefined), "box");
  assert.equal(iconFor("key"), "lock");
  assert.equal(iconFor("keyboard"), "box");
});

test("the phone reads updatedAt, errors, staleAfterMs and list icons, and still reads old surfaces", () => {
  const listed = readSurfaces({
    surfaces: [
      { plugin: "@ann/downloads", surface: "queue", title: { en: "Downloads" }, card: { kind: "list", staleAfterMs: 30000, items: [{ id: "a", title: "A", icon: "folder", action: { method: "run", label: "Pause" } }] }, methods: [{ name: "refresh", level: "read" }, { name: "run", level: "write" }], events: [], allowed: { read: true, write: true, control: false }, updatedAt: 1234, error: { code: "failed", message: "boom" } },
      { plugin: "builtin:media", surface: "media", title: null, card: null, methods: [], events: [], allowed: { read: true, write: false, control: false } },
    ],
  });
  assert.equal(listed[0].updatedAt, 1234);
  assert.deepEqual(listed[0].error, { code: "failed", message: "boom" });
  assert.equal(listed[0].card.staleAfterMs, 30000);
  assert.equal(listed[0].card.items[0].icon, "folder");
  assert.equal(listed[1].updatedAt, null);
  assert.equal(listed[1].error, null);
  assert.equal(listed[0].view.protocol, "fuyu-view/v1");
  assert.equal(listed[0].view.block.type, "list");
  assert.equal(readCard({ kind: "status", value: "1" }).staleAfterMs, undefined);
});

test("the phone reads native fuyu-view/v1 surfaces, rejects unsafe openUrl, and synthesizes compat cards", () => {
  const listed = readSurfaces({
    surfaces: [
      {
        plugin: "@ann/weather",
        surface: "now",
        title: { "zh-CN": "天气", en: "Weather" },
        card: null,
        view: {
          protocol: "fuyu-view/v1",
          title: { "zh-CN": "上海", en: "Shanghai" },
          staleAfterMs: 60_000,
          block: {
            type: "metric",
            value: "24°C",
            label: { "zh-CN": "当前温度", en: "Now" },
            tone: "info",
            progress: 0.7,
            actions: [
              { id: "bad", title: "Bad", dispatch: { kind: "openUrl", url: "javascript:alert(1)" } },
              { id: "open", title: { "zh-CN": "详情", en: "Details" }, dispatch: { kind: "openUrl", url: "https://fuyu.ing" } },
            ],
          },
        },
        methods: [{ name: "refresh", level: "read" }],
        events: [],
        allowed: { read: true, write: false, control: false },
        updatedAt: 5000,
      },
    ],
  });
  assert.equal(listed.length, 1);
  assert.equal(listed[0].view.protocol, "fuyu-view/v1");
  assert.equal(listed[0].view.block.type, "metric");
  assert.equal(listed[0].view.block.tone, "info");
  assert.equal(listed[0].view.block.actions.length, 1);
  assert.equal(listed[0].view.block.actions[0].id, "open");
  assert.equal(resolveViewText(listed[0].view.title, "en"), "Shanghai");
  assert.equal(listed[0].card.kind, "status");
  assert.equal(listed[0].card.value, "24°C");
  assert.equal(readViewDocument({ protocol: "unknown/v2", block: {} }), null);
});
