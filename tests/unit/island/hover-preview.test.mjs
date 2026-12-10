import assert from "node:assert/strict";
import test from "node:test";
import { aggregateContributions } from "../../../src/desktop/ui/features/plugin-kernel/islandContributions.ts";
import {
  DEFAULT_HOVER_PREVIEW_SOURCES,
  normalizeHoverPreviewSettings,
} from "../../../src/desktop/ui/lib/settings/hoverPreviewSettings.ts";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import {
  buildPreviewCards,
  matchHoverCardForChip,
  pickVisibleCards,
  previewHeight,
  previewWidth,
} from "../../../src/desktop/ui/windows/island/hoverPreview.ts";

const LABELS = {
  agent: "AI Agent",
  meeting: "Calendar",
  music: "Music",
  unread: "Messages",
  calendar: "Calendar",
  todo: "Todos",
  timer: "Timer",
  plugin: "Preview",
  clock: "Fuyu",
};

test("previewWidth grows collapsed width by 40, never shrinks below collapsed width, and widens for dual layout", () => {
  assert.equal(previewWidth(300, 560), 400);
  assert.equal(previewWidth(420, 560), 460);
  assert.equal(previewWidth(550, 560), 560);
  assert.equal(previewWidth(600, 560), 600);
  assert.equal(previewWidth(320, 560, true), 468);
});

test("previewHeight scales from collapsed bar height without clipping tall bars", () => {
  assert.equal(previewHeight(38), 90);
  assert.equal(previewHeight(46), 98);
  assert.equal(previewHeight(24), 90);
});

test("buildPreviewCards orders by priority, pins urgent items, and falls back to clock when empty", () => {
  const now = new Date(2026, 10, 25, 14, 30, 0);
  const empty = buildPreviewCards([], { homePage: "todo", now, locale: "en", labels: LABELS });
  assert.equal(empty.length, 1);
  assert.equal(empty[0].kind, "clock");
  assert.equal(empty[0].title, "14:30");

  const normal = buildPreviewCards(
    [
      { item: "todo.active", label: "Write docs", page: "todo", priority: 10 },
      { item: "music.lyric", label: "Song line", page: "music", priority: 30 },
      { item: "mail.unread", label: "3 unread", page: "messages", priority: 20 },
    ],
    { homePage: "todo", now, locale: "en", labels: LABELS },
  );
  assert.deepEqual(normal.map((c) => c.kind), ["music", "todo", "unread"]);
  assert.equal(pickVisibleCards(normal).length, 3);

  const urgent = buildPreviewCards(
    [
      { item: "music.lyric", label: "Song line", page: "music", priority: 30 },
      { item: "agent.approval", label: "Claude needs approval", page: "agents", priority: 80 },
    ],
    { homePage: "todo", now, locale: "en", labels: LABELS },
  );
  const shown = pickVisibleCards(urgent);
  assert.equal(shown.length, 1);
  assert.equal(shown[0].kind, "agent");
  assert.equal(shown[0].urgent, true);
});

test("buildPreviewCards consumes structured hoverCards, respects configured source filter/order, and handles empty actions", () => {
  const now = new Date(2026, 10, 25, 14, 30, 0);
  const hoverCards = [
    {
      kind: "hoverCard",
      id: "agent:status",
      category: "agent",
      priority: 70,
      page: "agents",
      title: "Fix hover preview",
      subtitle: "Running · 2 sessions",
      badge: "2",
      chips: "session-count",
    },
    {
      kind: "hoverCard",
      id: "music:now-playing",
      category: "music",
      priority: 65,
      page: "music",
      title: "Track A",
      subtitle: "Artist B",
      cover: "data:image/png;base64,abc",
      chips: "music",
      actionId: "media.play-pause",
      actionLabel: "Pause",
      actionIcon: "pause",
      secondaryActionId: "media.next",
      secondaryActionLabel: "Next",
      secondaryActionIcon: "next",
    },
    {
      kind: "hoverCard",
      id: "todo:summary",
      category: "todo",
      priority: 30,
      page: "todo",
      title: "Ship release",
      subtitle: "3 tasks left",
      badge: "3",
    },
  ];

  const reordered = buildPreviewCards([], {
    homePage: "todo",
    now,
    locale: "en",
    labels: LABELS,
    hoverCards,
    sources: ["todo", "music"],
  });
  assert.deepEqual(reordered.map((card) => card.kind), ["todo", "music"]);
  assert.equal(reordered[1].cover, "data:image/png;base64,abc");
  assert.equal(reordered[1].action?.id, "media.play-pause");
  assert.equal(reordered[1].secondaryAction?.id, "media.next");

  const dual = pickVisibleCards(reordered, "dual");
  assert.equal(dual.length, 2);
  assert.deepEqual(dual.map((card) => card.kind), ["todo", "music"]);

  const hidden = buildPreviewCards([], {
    homePage: "todo",
    now,
    locale: "en",
    labels: LABELS,
    sources: ["agent"],
    emptyAction: "hide",
  });
  assert.deepEqual(hidden, []);

  const summary = buildPreviewCards([], {
    homePage: "todo",
    now,
    locale: "en",
    labels: LABELS,
    sources: ["agent"],
    emptyAction: "summary",
    todaySummaryText: "All clear today",
  });
  assert.equal(summary.length, 1);
  assert.equal(summary[0].id, "summary:today");
  assert.equal(summary[0].subtitle, "All clear today");
});

test("matchHoverCardForChip resolves rich cards for hovered collapsed bar chips", () => {
  const hoverCards = [
    {
      kind: "hoverCard",
      id: "agent:status",
      category: "agent",
      priority: 70,
      page: "agents",
      title: "Claude",
      subtitle: "Running",
      chips: "session-count",
    },
  ];
  const matched = matchHoverCardForChip(hoverCards, ["session-count"]);
  assert.ok(matched);
  assert.equal(matched.kind, "agent");
  assert.equal(matched.contextual, true);
  assert.equal(matchHoverCardForChip(hoverCards, ["unknown-chip"]), null);
});

test("aggregateContributions collects and sorts hoverCards by urgency then priority", () => {
  const state = aggregateContributions(
    [
      [
        {
          kind: "hoverCard",
          id: "todo:1",
          category: "todo",
          priority: 40,
          page: "todo",
          title: "Task",
          subtitle: "1 left",
        },
        {
          kind: "hoverCard",
          id: "agent:1",
          category: "agent",
          priority: 20,
          urgent: true,
          page: "agents",
          title: "Approval",
          subtitle: "Waiting",
        },
      ],
    ],
    true,
  );
  assert.deepEqual(state.hoverCards.map((card) => card.id), ["agent:1", "todo:1"]);
});

test("normalizeHoverPreviewSettings preserves valid config and sanitizes invalid values", () => {
  assert.deepEqual(normalizeHoverPreviewSettings(undefined).previewSources, [...DEFAULT_HOVER_PREVIEW_SOURCES]);
  assert.deepEqual(normalizeHoverPreviewSettings({ previewSources: [] }).previewSources, []);
  assert.deepEqual(
    normalizeHoverPreviewSettings({ previewSources: ["music", "bogus", "music", "agent"] }).previewSources,
    ["music", "agent"],
  );
  const full = normalizeSettings({
    previewSources: ["todo", "clock"],
    previewEmptyAction: "hide",
    previewLayout: "dual",
    previewRotate: false,
    previewChipContext: false,
  });
  assert.deepEqual(full.previewSources, ["todo", "clock"]);
  assert.equal(full.previewEmptyAction, "hide");
  assert.equal(full.previewLayout, "dual");
  assert.equal(full.previewRotate, false);
  assert.equal(full.previewChipContext, false);
});
