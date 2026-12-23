import assert from "node:assert/strict";
import test from "node:test";
import { MAX_SCREENSHOTS } from "../../../packages/plugin-market/src/index.mjs";
import { matchesQuery } from "../../../src/desktop/ui/windows/settings/marketSearch.ts";
import { MAX_MARKET_SCREENSHOTS, browseSections, bulkUpdatable, bundledPluginNames, filterPluginsByScope, filterPluginsBySurface, formatInstallCount, githubAvatarUrl, includeUpdatablePlugins, installFraction, installProgressText, capabilityItems, categoryCounts, categoryNameMap, hasUpdate, inCategory, isCuratedPlugin, isDesktopCapabilityPlugin, isDesktopWidgetPlugin, isFirstFromPublisher, isIslandMarketPlugin, newListings, pluginCurationTier, pluginInstalls, pluginSurfaceKind, primaryCategory, recentUpdates, sortPlugins, weeklyNewPlugins, revocationsUnchecked } from "../../../src/desktop/ui/windows/settings/pluginMarketModel.ts";

const caps = (more = {}) => ({ unreviewed: false, network: [], nodeApis: [], provides: [], replaces: [], slots: [], ...more });
const candidate = (version, more = {}) => ({ version, sha256: "a", size: 1, publishedAt: "2026-11-10T00:00:00Z", confirmation: caps(), ...more });
const plugin = (name, more = {}) => {
  const official = name.startsWith("@fuyu/");
  return {
    name, official, publisher: { github: official ? "TixXin" : name.split("/")[0].replace("@", ""), official },
    displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "", en: "" }, categories: ["utilities"],
    installedVersion: null, enabled: false, source: null, revoked: false, install: candidate("1.0.0"), manual: null, autoUpdate: null, ...more,
  };
};

test("what a plugin does is listed from its manifest, with running programs, touching files and replacing services marked, with or without the node: prefix", () => {
  const items = capabilityItems(caps({ network: ["api.example.com"], nodeApis: ["node:child_process", "fs/promises", "node:crypto"], replaces: ["todos/v1"], slots: ["island.page/v1"] }));
  assert.deepEqual(items.map((item) => item.kind), ["replaces", "network", "runPrograms", "files", "nodeApis"]);
  const byKind = Object.fromEntries(items.map((item) => [item.kind, item]));
  assert.deepEqual(byKind.runPrograms, { kind: "runPrograms", detail: ["child_process"], sensitive: true });
  assert.deepEqual(byKind.files, { kind: "files", detail: ["fs/promises"], sensitive: true });
  assert.deepEqual(byKind.nodeApis, { kind: "nodeApis", detail: ["crypto"], sensitive: false });
  assert.deepEqual(byKind.network, { kind: "network", detail: ["api.example.com"], sensitive: false });
  assert.equal(byKind.replaces.sensitive, true);
});

test("a plugin that declares nothing lists nothing", () => {
  assert.deepEqual(capabilityItems(caps({ slots: ["island.page/v1"], provides: ["x/v1"], requiredPlugins: ["@fuyu/devices"] })), []);
});

test("services the plugin injects and the abilities it declares become what it can see and what it can do for you", () => {
  const items = capabilityItems(caps({
    network: ["api.example.com"],
    inject: { required: ["commands", "messages/v1", "clipboard/v1"], optional: ["system-context/v1", "island", "constructor", "approvals/v1"] },
    permissions: ["approvals:read", "approvals:decide", "system:read", "system:audio", "pointer:global", "toString"],
  }));
  assert.deepEqual(items.map((item) => item.kind), ["reads", "controls", "network"]);
  const byKind = Object.fromEntries(items.map((item) => [item.kind, item]));
  assert.deepEqual(byKind.reads, { kind: "reads", detail: ["app", "pointerGlobal", "clipboard", "approvals", "systemState"], sensitive: true });
  assert.deepEqual(byKind.controls, { kind: "controls", detail: ["decideApprovals", "paste", "volume"], sensitive: true });
});

test("a plugin that can offer tools to AI agents says so before it is installed", () => {
  for (const inject of [{ required: ["mcp"] }, { optional: ["mcp"] }]) {
    assert.deepEqual(capabilityItems(caps({ inject })), [{ kind: "controls", detail: ["agentTools"], sensitive: true }]);
  }
});

test("only harmless services and no declared abilities add nothing to see or do", () => {
  assert.deepEqual(capabilityItems(caps({ inject: { required: ["commands", "messages/v1", "timers/v1"], optional: ["island", "settings", "locale"] }, permissions: [] })), []);
  assert.deepEqual(capabilityItems(caps({ inject: null, permissions: null })), []);
});

test("the first-publisher notice only shows for a third-party publisher the user has nothing installed from", () => {
  const fresh = plugin("@ryo/clip-sync");
  assert.equal(isFirstFromPublisher(fresh, [fresh, plugin("@ryo/other")]), true);
  assert.equal(isFirstFromPublisher(fresh, [fresh, plugin("@ryo/other", { installedVersion: "1.0.0" })]), false);
  assert.equal(isFirstFromPublisher(plugin("@fuyu/rss"), []), false);
  assert.equal(isFirstFromPublisher(plugin("@ryo/clip-sync", { installedVersion: "1.0.0" }), []), false);
});

test("an update is only offered when the market has a different version the plugin can still run", () => {
  assert.equal(hasUpdate(plugin("@a/x", { installedVersion: "1.0.0", autoUpdate: candidate("1.1.0") })), true);
  assert.equal(hasUpdate(plugin("@a/x", { installedVersion: "1.1.0", autoUpdate: candidate("1.1.0") })), false);
  assert.equal(hasUpdate(plugin("@a/x", { installedVersion: "1.0.0", autoUpdate: candidate("1.1.0"), blocked: { reason: "engines" } })), false);
  assert.equal(hasUpdate(plugin("@a/x")), false);
});

test("update all takes every plugin with an update except the ones signed with a new key", () => {
  const plain = plugin("@fuyu/rss", { installedVersion: "1.0.0", autoUpdate: candidate("1.1.0") });
  const manual = plugin("@ryo/clip-sync", { installedVersion: "1.0.0", manual: candidate("1.2.0") });
  const rekeyed = plugin("@lin/pomo", { installedVersion: "0.4.0", manual: candidate("0.5.0", { trustChange: "unendorsed-key" }) });
  const rekeyedInConfirmation = plugin("@lin/stats", { installedVersion: "0.4.0", manual: candidate("0.5.0", { confirmation: caps({ trustChange: "endorsed-key" }) }) });
  const current = plugin("@fuyu/weather", { installedVersion: "1.0.0", autoUpdate: candidate("1.0.0") });
  const revoked = plugin("@x/bad", { installedVersion: "1.0.0", revoked: true, autoUpdate: candidate("1.1.0") });
  assert.deepEqual(bulkUpdatable([plain, manual, rekeyed, rekeyedInConfirmation, current, revoked, plugin("@fuyu/new")]).map((item) => item.name), ["@fuyu/rss", "@ryo/clip-sync"]);
});

test("browsing splits the market into updates, what is not installed and what is, each plugin in exactly one", () => {
  const plugins = [
    plugin("@a/owned", { categories: ["productivity", "utilities"], installedVersion: "1.0.0" }),
    plugin("@a/two", { categories: ["productivity"] }),
    plugin("@a/updating", { categories: ["productivity"], installedVersion: "1.0.0", autoUpdate: candidate("2.0.0") }),
    plugin("@a/plain", { categories: [] }),
  ];
  const sections = browseSections(plugins, "recommended");
  assert.deepEqual(sections.updates.map((item) => item.name), ["@a/updating"]);
  assert.deepEqual(sections.fresh.map((item) => item.name), ["@a/two", "@a/plain"]);
  assert.deepEqual(sections.owned.map((item) => item.name), ["@a/owned"]);
  assert.deepEqual(categoryCounts(plugins), [{ id: "productivity", count: 3 }]);
});

test("a plugin counts once, under its first category; the chips add up to the plugin count and search still sees every category", () => {
  const plugins = [
    plugin("@fuyu/ecdict", { categories: ["utilities", "productivity"] }),
    plugin("@fuyu/pomodoro", { categories: ["productivity", "utilities"] }),
    plugin("@fuyu/github", { categories: ["developer", "messages"] }),
    plugin("@fuyu/weather", { categories: ["information"] }),
  ];
  const counts = categoryCounts(plugins);
  assert.equal(counts.reduce((sum, item) => sum + item.count, 0), plugins.length);
  assert.deepEqual(counts.map((item) => item.id), ["utilities", "productivity", "developer", "information"]);
  assert.equal(primaryCategory(plugins[0]), "utilities");
  assert.equal(primaryCategory(plugin("@a/none", { categories: [] })), null);
  assert.deepEqual(plugins.filter((item) => inCategory(item, "productivity")).map((item) => item.name), ["@fuyu/pomodoro"]);
  const names = categoryNameMap(plugins, (id) => ({ messages: "消息" })[id] ?? id);
  assert.equal(names.messages, "消息");
  assert.equal(matchesQuery(plugins[2], "消息", names), true);
});

test("recommended order puts installable official plugins first, then third-party, then what is already installed, and ones that cannot be installed last; recent sorts by release date", () => {
  const blocked = plugin("@a/old", { install: null, blocked: { reason: "engines" } });
  const third = plugin("@a/third", { install: candidate("1.0.0", { publishedAt: "2026-11-18T00:00:00Z" }) });
  const official = plugin("@fuyu/official", { install: candidate("1.0.0", { publishedAt: "2026-10-01T00:00:00Z" }) });
  const owned = plugin("@fuyu/owned", { installedVersion: "1.0.0" });
  const updating = plugin("@fuyu/updating", { installedVersion: "1.0.0", autoUpdate: candidate("2.0.0") });
  assert.deepEqual(sortPlugins([blocked, owned, third, updating, official], "recommended").map((item) => item.name), ["@fuyu/updating", "@fuyu/official", "@a/third", "@fuyu/owned", "@a/old"]);
  assert.deepEqual(sortPlugins([blocked, third, official], "recommended").map((item) => item.name), ["@fuyu/official", "@a/third", "@a/old"]);
  assert.deepEqual(sortPlugins([official, blocked, third], "recent").map((item) => item.name), ["@a/third", "@fuyu/official", "@a/old"]);
});

test("newest sorts by the later of initial listing and latest release, preferring newly listed plugins on ties", () => {
  const veteran = plugin("@a/veteran", { firstPublishedAt: "2026-09-01T00:00:00Z", install: candidate("3.0.0", { publishedAt: "2026-11-18T00:00:00Z" }) });
  const sameDayNew = plugin("@fuyu/base-desktop-widgets", { installedVersion: "1.0.0", firstPublishedAt: "2026-11-18T00:00:00Z", install: candidate("1.0.0", { publishedAt: "2026-11-18T00:00:00Z" }) });
  const rookie = plugin("@a/rookie", { firstPublishedAt: "2026-11-12T00:00:00Z", install: candidate("1.0.0", { publishedAt: "2026-11-12T00:00:00Z" }) });
  const middle = plugin("@a/middle", { firstPublishedAt: "2026-10-01T00:00:00Z", install: candidate("1.0.0", { publishedAt: "2026-10-01T00:00:00Z" }) });
  assert.deepEqual(sortPlugins([veteran, middle, rookie, sameDayNew], "newest").map((item) => item.name), ["@fuyu/base-desktop-widgets", "@a/veteran", "@a/rookie", "@a/middle"]);
  assert.deepEqual(sortPlugins([veteran, rookie, middle], "recent").map((item) => item.name), ["@a/veteran", "@a/rookie", "@a/middle"]);
});

const day = 24 * 60 * 60 * 1000;
const now = Date.parse("2026-12-30T12:00:00Z");
const listedDaysAgo = (name, days) => plugin(name, { firstPublishedAt: new Date(now - days * day).toISOString() });

test("nothing is new until the market has been open a month, so a young market does not flag every plugin", () => {
  const plugins = [listedDaysAgo("@a/one", 1), listedDaysAgo("@a/two", 5)];
  assert.deepEqual([...newListings(plugins, new Date(now - 29 * day).toISOString(), now)], []);
  assert.deepEqual([...newListings(plugins, null, now)], []);
  assert.deepEqual([...newListings(plugins, new Date(now - 31 * day).toISOString(), now)].sort(), ["@a/one", "@a/two"]);
});

test("after the first month only plugins first listed in the last 14 days are new, whatever their latest release", () => {
  const since = new Date(now - 90 * day).toISOString();
  const plugins = [
    listedDaysAgo("@a/fresh", 13),
    listedDaysAgo("@a/stale", 15),
    plugin("@a/updated", { firstPublishedAt: new Date(now - 60 * day).toISOString(), install: candidate("2.0.0", { publishedAt: new Date(now - day).toISOString() }) }),
    plugin("@a/unknown", { firstPublishedAt: null }),
    listedDaysAgo("@a/future", -2),
  ];
  assert.deepEqual([...newListings(plugins, since, now)], ["@a/fresh"]);
});

test("revoked or blocked plugins get neither the new badge nor the recently updated one", () => {
  const since = new Date(now - 90 * day).toISOString();
  const updatedLater = { firstPublishedAt: new Date(now - 60 * day).toISOString(), install: candidate("2.0.0", { publishedAt: new Date(now - day).toISOString() }) };
  const plugins = [
    listedDaysAgo("@a/fresh", 3),
    plugin("@a/revoked", { revoked: true, firstPublishedAt: new Date(now - 3 * day).toISOString() }),
    plugin("@a/blocked", { blocked: true, firstPublishedAt: new Date(now - 3 * day).toISOString() }),
    plugin("@a/revoked-update", { revoked: true, ...updatedLater }),
    plugin("@a/update", updatedLater),
  ];
  assert.deepEqual([...newListings(plugins, since, now)], ["@a/fresh"]);
  assert.deepEqual([...recentUpdates(plugins, since, now).keys()], ["@a/update"]);
});

test("weeklyNewPlugins lists runnable plugins first listed within 7 days including installed ones, and recentUpdates marks non-new plugins updated within 7 days", () => {
  const since = new Date(now - 90 * day).toISOString();
  const autoInstalledNew = plugin("@fuyu/base-desktop-widgets", {
    installedVersion: "1.0.0",
    firstPublishedAt: new Date(now - 0.5 * day).toISOString(),
    install: candidate("1.0.0", { publishedAt: new Date(now - 0.5 * day).toISOString() }),
  });
  const fiveDaysNew = listedDaysAgo("@a/five", 5);
  const tenDaysNew = listedDaysAgo("@a/ten", 10);
  const blockedNew = plugin("@a/blocked", { firstPublishedAt: new Date(now - day).toISOString(), install: null, blocked: { reason: "platform" } });
  const revokedNew = plugin("@a/revoked", { firstPublishedAt: new Date(now - day).toISOString(), revoked: true });
  const updatedVeteran = plugin("@fuyu/weather", {
    installedVersion: "1.9.1",
    firstPublishedAt: new Date(now - 60 * day).toISOString(),
    install: candidate("1.10.0", { publishedAt: new Date(now - day).toISOString() }),
    autoUpdate: candidate("1.10.0", { publishedAt: new Date(now - day).toISOString() }),
  });
  const oldUpdate = plugin("@fuyu/old-update", {
    firstPublishedAt: new Date(now - 60 * day).toISOString(),
    install: candidate("1.2.0", { publishedAt: new Date(now - 9 * day).toISOString() }),
  });
  const list = [fiveDaysNew, autoInstalledNew, tenDaysNew, blockedNew, revokedNew, updatedVeteran, oldUpdate];
  assert.deepEqual(weeklyNewPlugins(list, since, now).map((item) => item.name), ["@fuyu/base-desktop-widgets", "@a/five"]);
  assert.deepEqual(weeklyNewPlugins(list, new Date(now - 10 * day).toISOString(), now), []);
  assert.deepEqual([...recentUpdates(list, since, now).entries()], [["@fuyu/weather", "1.10.0"]]);
});

test("the market detail shows as many screenshots as the index allows", () => {
  assert.equal(MAX_MARKET_SCREENSHOTS, MAX_SCREENSHOTS);
});

test("a publisher avatar comes from GitHub only for a valid login, at the asked size", () => {
  assert.equal(githubAvatarUrl("ShengLin1001", 32), "https://avatars.githubusercontent.com/ShengLin1001?s=32");
  assert.equal(githubAvatarUrl(" ryo ", 8), "https://avatars.githubusercontent.com/ryo?s=16");
  for (const bad of ["", null, undefined, "-ryo", "ryo-", "a--b", "ryo/other", "../ryo", "r?y", "a".repeat(40)]) assert.equal(githubAvatarUrl(bad, 32), null, String(bad));
});

test("install progress counts every step, downloads by bytes and unknown sizes as unknown", () => {
  const at = (more) => ({ name: "@a/app", plugin: "@a/app", version: "1.0.0", step: 1, steps: 1, phase: "download", received: 0, total: 100, ...more });
  assert.equal(installFraction(null), null);
  assert.equal(installFraction(at({ received: 25 })), 0.25);
  assert.equal(installFraction(at({ received: 250 })), 1);
  assert.equal(installFraction(at({ total: null })), null);
  assert.equal(installFraction(at({ phase: "install" })), 1);
  assert.equal(installFraction(at({ step: 1, steps: 2, received: 50 })), 0.25);
  assert.equal(installFraction(at({ step: 2, steps: 2, received: 0 })), 0.5);
});

test("install progress names the required plugin while it goes in first, then the bytes, then the phase", () => {
  const text = { label: "", download: (received, total) => `${received}/${total}`, dependency: (name, step, steps) => `${name} ${step}/${steps}`, install: "install", start: "start" };
  const at = (more) => ({ name: "@a/app", plugin: "@a/app", version: "1.0.0", step: 2, steps: 2, phase: "download", received: 2048, total: 4096, ...more });
  assert.equal(installProgressText(at({ plugin: "@a/base", step: 1 }), text, (id) => id.toUpperCase()), "@A/BASE 1/2");
  assert.equal(installProgressText(at({}), text, (id) => id), "2 KB/4 KB");
  assert.equal(installProgressText(at({ total: null }), text, (id) => id), "2 KB/null");
  assert.equal(installProgressText(at({ phase: "install" }), text, (id) => id), "install");
  assert.equal(installProgressText(at({ plugin: "@a/base", phase: "start" }), text, (id) => id), "start");
});

test("curated scope keeps runnable official, installed, cooled or bundled plugins and leaves blocked, warned, unreviewed, empty-desc or fresh third-party ones to All", () => {
  const official = plugin("@fuyu/rss", { description: { "zh-CN": "订阅", en: "RSS" } });
  const installedThird = plugin("@a/owned", { installedVersion: "1.0.0" });
  const cooledThird = plugin("@a/linear", { description: { "zh-CN": "同步任务", en: "Sync issues" } });
  const freshThird = plugin("@a/fresh", { description: { "zh-CN": "新插件", en: "New" }, install: candidate("1.0.0", { fresh: true }) });
  const bundledFresh = plugin("@a/bundled", { description: { "zh-CN": "套装成员", en: "In bundle" }, install: candidate("1.0.0", { fresh: true }) });
  const noDesc = plugin("@a/nodesc", { description: { "zh-CN": "", en: "   " } });
  const warned = plugin("@a/warned", { description: { "zh-CN": "有警告", en: "Warned" }, install: candidate("1.0.0", { warned: true }) });
  const unreviewed = plugin("@a/unreviewed", { description: { "zh-CN": "未审", en: "Unreviewed" }, install: candidate("1.0.0", { confirmation: caps({ unreviewed: true }) }) });
  const blocked = plugin("@a/blocked", { description: { "zh-CN": "不可用", en: "Blocked" }, install: null, blocked: { reason: "platform" } });
  const revoked = plugin("@a/revoked", { description: { "zh-CN": "撤销", en: "Revoked" }, revoked: true });
  const bundled = bundledPluginNames([{ id: "focus", displayName: { "zh-CN": "专注", en: "Focus" }, description: { "zh-CN": "", en: "" }, onboarding: false, members: [{ name: "@a/bundled", state: "available" }] }]);

  const list = [official, installedThird, cooledThird, freshThird, bundledFresh, noDesc, warned, unreviewed, blocked, revoked];
  assert.equal(isCuratedPlugin(official, bundled), true);
  assert.equal(isCuratedPlugin(installedThird, bundled), true);
  assert.equal(isCuratedPlugin(cooledThird, bundled), true);
  assert.equal(isCuratedPlugin(freshThird, bundled), false);
  assert.equal(isCuratedPlugin(bundledFresh, bundled), true);
  assert.equal(isCuratedPlugin(noDesc, bundled), false);
  assert.equal(isCuratedPlugin(warned, bundled), false);
  assert.equal(isCuratedPlugin(unreviewed, bundled), false);
  assert.equal(isCuratedPlugin(blocked, bundled), false);
  assert.equal(isCuratedPlugin(revoked, bundled), false);

  assert.deepEqual(filterPluginsByScope(list, "curated", bundled).map((item) => item.name), ["@fuyu/rss", "@a/owned", "@a/linear", "@a/bundled"]);
  assert.equal(filterPluginsByScope(list, "all", bundled).length, list.length);
});

test("a team source's plugins show in the curated scope, since the user chose that source, unless they are warned or blocked", () => {
  const origin = { id: "team-0123456789abcdef", name: "Acme" };
  const team = plugin("@acme/tool", { description: { "zh-CN": "内部工具", en: "Internal tool" }, origin, install: candidate("1.0.0", { fresh: true, confirmation: caps({ unreviewed: true, origin }) }) });
  const warned = plugin("@acme/warned", { description: { "zh-CN": "有警告", en: "Warned" }, origin, install: candidate("1.0.0", { warned: true, confirmation: caps({ unreviewed: true, origin }) }) });
  const blocked = plugin("@acme/blocked", { description: { "zh-CN": "不可用", en: "Blocked" }, origin, install: null, blocked: { reason: "platform" } });
  assert.equal(isCuratedPlugin(team, new Set()), true);
  assert.equal(isCuratedPlugin(warned, new Set()), false);
  assert.equal(isCuratedPlugin(blocked, new Set()), false);
});

test("surface classification separates island plugins, pure desktop widgets, and hybrid plugins", () => {
  const pureIsland = plugin("@fuyu/launcher", { slots: ["island.page/v1"] });
  const pureDesktop = plugin("@a/zen-clock", { kind: "desktop-widget", slots: ["desktop.widget/v1"] });
  const inferredDesktop = plugin("@a/photo-frame", { slots: ["desktop.widget/v1"] });
  const inferredHybrid = plugin("@fuyu/weather", { slots: ["island.page/v1", "island.widget/v1"] });
  const explicitHybrid = plugin("@a/all-in-one", { kind: "hybrid", slots: ["island.page/v1", "desktop.widget/v1"] });
  const desktopFoundation = plugin("@fuyu/base-desktop-widgets", {
    slots: ["settings.section/v1"],
    install: candidate("1.0.0", {
      confirmation: caps({
        official: true,
        provides: ["fuyu.desktop-widgets/v1"],
        inject: { required: ["desktop.canvas/v1", "settings.kv/v1"], optional: [] },
        permissions: ["desktop:layout", "desktop:media", "settings:desktop-widgets"],
        slots: ["settings.section/v1"],
      }),
    }),
  });
  const list = [pureIsland, pureDesktop, inferredDesktop, inferredHybrid, explicitHybrid, desktopFoundation];

  assert.equal(pluginSurfaceKind(pureIsland), "island");
  assert.equal(pluginSurfaceKind(pureDesktop), "desktop-widget");
  assert.equal(pluginSurfaceKind(inferredDesktop), "desktop-widget");
  assert.equal(pluginSurfaceKind(inferredHybrid), "hybrid");
  assert.equal(pluginSurfaceKind(explicitHybrid), "hybrid");
  assert.equal(pluginSurfaceKind(desktopFoundation), "island");

  assert.equal(isDesktopWidgetPlugin(pureIsland), false);
  assert.equal(isDesktopWidgetPlugin(pureDesktop), true);
  assert.equal(isDesktopWidgetPlugin(desktopFoundation), false);
  assert.equal(isDesktopCapabilityPlugin(pureIsland), false);
  assert.equal(isDesktopCapabilityPlugin(desktopFoundation), true);
  assert.equal(isIslandMarketPlugin(pureDesktop), false);
  assert.equal(isIslandMarketPlugin(inferredHybrid), true);

  assert.deepEqual(filterPluginsBySurface(list, "island").map((item) => item.name), ["@fuyu/launcher", "@fuyu/weather", "@a/all-in-one", "@fuyu/base-desktop-widgets"]);
  assert.deepEqual(filterPluginsBySurface(list, "desktop-widget").map((item) => item.name), ["@a/zen-clock", "@a/photo-frame", "@fuyu/weather", "@a/all-in-one", "@fuyu/base-desktop-widgets"]);
});

test("maintainer curation tiers enter curated scope, rank official > recommended > verified > community, and format install counts", () => {
  const desc = { "zh-CN": "有简介", en: "Has summary" };
  const communityFresh = plugin("@a/new", { description: desc, install: candidate("1.0.0", { fresh: true }) });
  const recommendedFresh = plugin("@a/pick", {
    description: desc,
    install: candidate("1.0.0", { fresh: true }),
    curation: { tier: "recommended", reviewedBy: "TixXin", note: { "zh-CN": "推荐", en: "Recommended" } },
    stats: { installs: 420 },
  });
  const verifiedLow = plugin("@a/ver-low", {
    description: desc,
    install: candidate("1.0.0", { fresh: true }),
    curation: { tier: "verified" },
    stats: { installs: 150 },
  });
  const verifiedHigh = plugin("@a/ver-high", {
    description: desc,
    curation: { tier: "verified" },
    stats: { installs: 2400 },
  });
  const official = plugin("@fuyu/weather", { description: desc });

  assert.equal(pluginCurationTier(official), "official");
  assert.equal(pluginCurationTier(recommendedFresh), "recommended");
  assert.equal(pluginCurationTier(verifiedLow), "verified");
  assert.equal(pluginCurationTier(communityFresh), "community");

  assert.equal(isCuratedPlugin(communityFresh), false);
  assert.equal(isCuratedPlugin(recommendedFresh), true);
  assert.equal(isCuratedPlugin(verifiedLow), true);

  const sorted = sortPlugins([communityFresh, verifiedLow, recommendedFresh, verifiedHigh, official], "recommended");
  assert.deepEqual(sorted.map((item) => item.name), ["@fuyu/weather", "@a/pick", "@a/ver-high", "@a/ver-low", "@a/new"]);

  assert.equal(pluginInstalls(verifiedHigh), 2400);
  assert.equal(pluginInstalls(communityFresh), null);
  assert.equal(formatInstallCount(850, "zh-CN"), "850");
  assert.equal(formatInstallCount(1250, "en"), "1.3k");
  assert.equal(formatInstallCount(15200, "zh-CN"), "1.5万");
  assert.equal(formatInstallCount(15200, "en"), "15.2k");
});

test("includeUpdatablePlugins preserves installed plugins with warned or unreviewed updates when time-sorting curated scope", () => {
  const curated = plugin("@fuyu/rss", { description: { "zh-CN": "订阅", en: "RSS" }, install: candidate("1.0.0", { publishedAt: "2026-11-10T00:00:00Z" }) });
  const warnedUpdate = plugin("@a/warned-owned", {
    description: { "zh-CN": "已装待更", en: "Owned warned update" },
    installedVersion: "1.0.0",
    manual: candidate("1.1.0", { warned: true, publishedAt: "2026-11-20T00:00:00Z" }),
  });
  const unreviewedUpdate = plugin("@a/unreviewed-owned", {
    description: { "zh-CN": "未审待更", en: "Owned unreviewed update" },
    installedVersion: "1.0.0",
    manual: candidate("1.2.0", { publishedAt: "2026-11-19T00:00:00Z", confirmation: caps({ unreviewed: true }) }),
  });
  const warnedUninstalled = plugin("@a/warned-fresh", {
    description: { "zh-CN": "未装有警告", en: "Uninstalled warned" },
    install: candidate("1.0.0", { warned: true, publishedAt: "2026-11-21T00:00:00Z" }),
  });
  const all = [curated, warnedUpdate, unreviewedUpdate, warnedUninstalled];
  const scoped = filterPluginsByScope(all, "curated");
  assert.deepEqual(scoped.map((item) => item.name), ["@fuyu/rss"]);
  const merged = includeUpdatablePlugins(all, scoped);
  assert.deepEqual(sortPlugins(merged, "recent").map((item) => item.name), ["@a/warned-owned", "@a/unreviewed-owned", "@fuyu/rss"]);
  assert.deepEqual(sortPlugins(merged, "newest").map((item) => item.name), ["@a/warned-owned", "@a/unreviewed-owned", "@fuyu/rss"]);
});

test("which versions count as unchecked follows the lists of their own sources, including what is installed along", () => {
  const team = { id: "team-1", name: "Acme" };
  const plugins = [
    plugin("@fuyu/weather"),
    plugin("@acme/board", { origin: team, install: candidate("1.0.0", { confirmation: caps({ requiredPlugins: ["@fuyu/weather"] }) }) }),
    plugin("@acme/plain", { origin: team }),
  ];
  const unchecked = (official, own, names) => revocationsUnchecked({ plugins, revocationWarning: official, sources: [{ id: "official" }, { id: "team-1", revocationWarning: own }] }, names);
  assert.equal(unchecked(null, null, ["@acme/board", "@fuyu/weather"]), null);
  assert.equal(unchecked("network", null, ["@fuyu/weather"]), "one");
  assert.equal(unchecked("network", null, ["@acme/plain"]), null);
  assert.equal(unchecked("network", null, ["@acme/board"]), "many");
  assert.equal(unchecked(null, "behind", ["@acme/plain"]), "one");
  assert.equal(unchecked(null, "behind", ["@acme/plain", "@fuyu/weather"]), "many");
  assert.equal(unchecked(null, "behind", ["@fuyu/weather"]), null);
  assert.equal(unchecked("network", "behind", ["@acme/gone"]), null);
  assert.equal(unchecked("network", null, []), null);
  assert.equal(revocationsUnchecked(null, ["@fuyu/weather"]), null);
});
