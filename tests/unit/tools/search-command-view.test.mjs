import assert from "node:assert/strict";
import { test } from "node:test";
import { commandFallbackItems, commandOfEntry, viewCommandsOf } from "../../../src/desktop/ui/features/search/commandTarget.ts";
import { buildFallbackRows, normalizeSearchFallbacks } from "../../../src/desktop/ui/features/search/fallbacks.ts";
import { pageTarget } from "../../../src/desktop/ui/features/search/pageTarget.ts";
import {
  actionsOf,
  formValuesOf,
  groupsOf,
  imageSrc,
  matchesShortcut,
  mergeViewPatch,
  missingField,
  primaryOf,
  rowsOf,
  safeColor,
  shortcutLabel,
  textOf,
  usableShortcut,
} from "../../../src/desktop/ui/features/search/command-view/viewModel.ts";
import {
  actionDispatchesOf,
  asLegacyCommandView,
  documentActionsOf,
  isRichBlockDocument,
  isViewDocument,
  mergeQuickPanelPatch,
  normalizeQuickPanelDocument,
  viewTitleOf,
} from "../../../src/desktop/ui/features/search/command-view/viewV1.ts";

const list = {
  type: "list",
  sections: [
    { id: "a", title: { "zh-CN": "最近", en: "Recent" }, items: [{ id: "1", title: "Alpha", keywords: ["first"], actions: [{ id: "x", title: "X" }, { id: "y", title: "Y", primary: true }] }] },
    { id: "b", items: [{ id: "2", title: { "zh-CN": "贝塔", en: "Beta" }, subtitle: "two" }, { id: "3", title: "Gamma" }] },
  ],
};

const key = (keyName, extra = {}) => ({ key: keyName, metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, ...extra });

test("host filtering keeps sections, numbers rows across them and matches keywords", () => {
  assert.deepEqual(rowsOf(groupsOf(list, "", "en")).map((row) => row.item.id), ["1", "2", "3"]);
  const filtered = groupsOf(list, "first", "en");
  assert.deepEqual(filtered.map((group) => [group.title, group.start, group.rows.map((row) => row.item.id)]), [["Recent", 0, ["1"]]]);
  assert.deepEqual(rowsOf(groupsOf(list, "two", "zh-CN")).map((row) => [row.item.id, row.section]), [["2", "b"]]);
  const pluginFiltered = { ...list, searchBar: { filtering: "plugin" } };
  assert.equal(rowsOf(groupsOf(pluginFiltered, "zzz", "en")).length, 3, "a plugin-filtered list shows what the plugin sent");
  assert.equal(textOf({ en: "Only English" }, "zh-CN"), "Only English");
});

test("Enter runs the primary action, else the first; a view's own actions apply when nothing is selected", () => {
  const rows = rowsOf(groupsOf(list, "", "en"));
  assert.equal(primaryOf(actionsOf(list, rows[0])).id, "y");
  assert.equal(primaryOf(actionsOf(list, rows[1])), null);
  const detail = { type: "detail", markdown: "", actions: [{ id: "a", title: "A" }] };
  assert.equal(primaryOf(actionsOf(detail, null)).id, "a");
});

test("shortcuts follow mod per platform and Fuyu's own keys cannot be taken", () => {
  assert.ok(matchesShortcut(key("c", { metaKey: true }), "mod+c", true));
  assert.ok(!matchesShortcut(key("c", { ctrlKey: true }), "mod+c", true));
  assert.ok(matchesShortcut(key("C", { ctrlKey: true, shiftKey: true }), "mod+shift+c", false));
  assert.ok(!matchesShortcut(key("k", { metaKey: true }), "mod+k", true));
  assert.ok(!usableShortcut("escape") && !usableShortcut("enter") && !usableShortcut("mod+tab") && usableShortcut("mod+enter"));
  assert.equal(shortcutLabel("mod+shift+enter", true), "⌘⇧↩");
  assert.equal(shortcutLabel("mod+d", false), "Ctrl+D");
});

test("patches merge like the host: appendMarkdown extends a detail, replace swaps the view, the type never changes", () => {
  const detail = { type: "detail", markdown: "a" };
  assert.equal(mergeViewPatch(detail, { appendMarkdown: "b" }).markdown, "ab");
  assert.equal(mergeViewPatch(detail, { type: "list", isLoading: true }).type, "detail");
  assert.deepEqual(mergeViewPatch(detail, { replace: list }), list);
});

test("forms start from given values and stop on the first empty required field", () => {
  const form = {
    type: "form",
    fields: [
      { id: "name", type: "text", title: "Name", required: true },
      { id: "kind", type: "select", title: "Kind", options: [{ value: "a", title: "A" }] },
      { id: "done", type: "checkbox", title: "Done", required: true },
    ],
    values: { name: "x" },
    submit: { title: "Go" },
  };
  const values = formValuesOf(form);
  assert.deepEqual(values, { name: "x", kind: "a", done: false });
  assert.equal(missingField(form.fields, values), null);
  assert.equal(missingField(form.fields, { ...values, name: "" }).id, "name");
});

test("images resolve inside the plugin's own package and colours must be plain", () => {
  assert.equal(imageSrc("http://fuyu-plugin.localhost", "@Ann/marks", "./assets/a b.png"), "http://fuyu-plugin.localhost/packages/@ann/marks/assets/a%20b.png");
  assert.equal(imageSrc("base", "@ann/marks", "../other/x.png"), null);
  assert.equal(imageSrc("base", "@ann/marks", "https://example.com/x.png"), null);
  assert.equal(imageSrc("base", "@ann/marks", "data:image/png;base64,AA"), "data:image/png;base64,AA");
  assert.equal(safeColor("#ff8800"), "#ff8800");
  assert.equal(safeColor("rgb(1, 2, 3)"), "rgb(1, 2, 3)");
  assert.equal(safeColor("url(https://x)"), null);
});

test("view and fallback commands come from commands/v1, and fallback rows are never stored", () => {
  const items = [
    { pluginId: "@ann/marks", pluginName: { en: "Marks" }, id: "find", title: { "zh-CN": "找", en: "Find" }, active: true, mode: "view", fallback: true },
    { pluginId: "@ann/marks", pluginName: null, id: "plain", title: { en: "Plain" }, active: true, mode: "run" },
    { pluginId: "@ann/off", pluginName: null, id: "find", title: { en: "Off" }, active: false, mode: "view", fallback: true },
    { pluginId: "search", pluginName: null, id: "open", title: { en: "Open" }, active: true, mode: "view" },
  ];
  const byKey = viewCommandsOf(items);
  assert.deepEqual([...byKey.keys()], ["@ann/marks#find"]);
  assert.deepEqual(commandOfEntry({ source: "commands", id: "@ann/marks#find" }), { plugin: "@ann/marks", command: "find" });
  assert.equal(commandOfEntry({ source: "files", id: "@ann/marks#find" }), null);
  const fallbackItems = commandFallbackItems(byKey, "zh-CN");
  assert.deepEqual(fallbackItems, [{ kind: "command", plugin: "@ann/marks", command: "find", title: "找", pluginName: "Marks", view: true }]);
  const rows = buildFallbackRows(" docs ", fallbackItems, { commandSubtitle: (plugin, query) => `${plugin}:${query}`, badge: "B" });
  assert.deepEqual(rows.map((row) => [row.title, row.subtitle]), [["找", "Marks:docs"]]);
  assert.deepEqual(normalizeSearchFallbacks({ version: 1, items: fallbackItems }), []);
});

test("run and action results open built-in pages, or only the asking plugin's own island pages", () => {
  const pages = [
    { id: "marks-page", owner: "@ann/marks", external: true },
    { id: "other-page", owner: "@bob/other", external: true },
  ];
  assert.equal(pageTarget("todo", null, pages), "todo");
  assert.equal(pageTarget("marks-page", "@ann/marks", pages), "marks-page");
  assert.equal(pageTarget("other-page", "@ann/marks", pages), null);
  assert.equal(pageTarget("marks-page", null, pages), null);
  assert.equal(pageTarget("missing", "@ann/marks", pages), null);
});

test("quick panel consumes fuyu-view/v1 documents alongside legacy CommandViews", () => {
  const stackDoc = {
    protocol: "fuyu-view/v1",
    id: "status",
    title: { "zh-CN": "状态面板", en: "Status Panel" },
    block: {
      type: "stack",
      direction: "vertical",
      children: [
        {
          type: "metric",
          value: "98%",
          label: "Health",
          tone: "success",
          actions: [
            { id: "run-check", title: "Check", primary: true, dispatch: { kind: "command", command: "health.check", args: { deep: true } } },
            { id: "send", title: "Send", dispatch: { kind: "intent", payloadType: "text/plain", data: { text: "98%" } } },
          ],
        },
        {
          type: "controls",
          items: [
            { kind: "toggle", id: "auto", label: "Auto", value: true, action: { id: "toggle-auto", title: "Auto", dispatch: { kind: "callback", action: "setAuto" } } },
          ],
        },
      ],
    },
  };
  assert.equal(isViewDocument(stackDoc), true);
  assert.equal(isRichBlockDocument(stackDoc), true);
  assert.equal(viewTitleOf(stackDoc, "en"), "Status Panel");
  assert.equal(asLegacyCommandView(stackDoc, "en"), null);
  const dispatches = actionDispatchesOf(stackDoc);
  assert.deepEqual(dispatches.get("run-check"), { kind: "command", command: "health.check", args: { deep: true } });
  assert.deepEqual(dispatches.get("send"), { kind: "intent", payloadType: "text/plain", data: { text: "98%" } });
  assert.deepEqual(dispatches.get("toggle-auto"), { kind: "callback", action: "setAuto" });

  const v1List = {
    protocol: "fuyu-view/v1",
    title: { "zh-CN": "列表", en: "List" },
    block: {
      type: "list",
      items: [
        {
          id: "row-1",
          title: "Item 1",
          actions: [{ id: "open", title: "Open", primary: true, dispatch: { kind: "openUrl", url: "https://fuyu.ing" } }],
        },
      ],
    },
  };
  const legacyList = asLegacyCommandView(v1List, "en");
  assert.equal(legacyList?.type, "list");
  assert.equal(legacyList?.sections[0]?.items[0]?.actions?.[0]?.openUrl, "https://fuyu.ing");

  const normalizedLegacy = normalizeQuickPanelDocument(list, "en");
  assert.equal(normalizedLegacy?.protocol, "fuyu-view/v1");
  assert.equal(normalizedLegacy?.block.type, "list");

  const v1Detail = { protocol: "fuyu-view/v1", title: "Log", block: { type: "detail", markdown: "line1\n", actions: [{ id: "c", title: "Copy", dispatch: { kind: "copy", text: "line1" } }] } };
  assert.equal(documentActionsOf(v1Detail).length, 1);
  const patched = mergeQuickPanelPatch(v1Detail, { appendMarkdown: "line2" });
  assert.equal(isViewDocument(patched) && patched.block.type === "detail" && patched.block.markdown, "line1\nline2");
});
