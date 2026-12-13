import assert from "node:assert/strict";
import test from "node:test";
import { suggestedPlugins } from "../../../src/desktop/ui/windows/settings/pluginSuggestions.ts";

const candidate = (more = {}) => ({ version: "1.0.0", sha256: "a", size: 1, publishedAt: "2026-11-10T00:00:00Z", confirmation: { unreviewed: false, network: [], nodeApis: [], provides: [], replaces: [], slots: [] }, ...more });
const plugin = (name, more = {}) => ({
  name, official: name.startsWith("@fuyu/"), publisher: { github: "someone", official: false },
  displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "做一件事", en: "Does a thing" }, categories: [],
  installedVersion: null, enabled: false, source: null, revoked: false, install: candidate(), manual: null, autoUpdate: null, ...more,
});
const suggested = (plugins) => suggestedPlugins({ plugins }).map((item) => item.name);

test("only plugins the market vouches for are suggested", () => {
  const unreviewed = candidate({ confirmation: { ...candidate().confirmation, unreviewed: true } });
  assert.deepEqual(suggested([
    plugin("@a/installed", { installedVersion: "1.0.0" }),
    plugin("@a/warned", { revocation: { level: "warn", reasons: [] } }),
    plugin("@a/revoked", { revoked: true }),
    plugin("@a/blocked", { install: null, blocked: { reason: "platform" } }),
    plugin("@a/unreviewed", { install: unreviewed }),
    plugin("@a/fresh", { install: candidate({ fresh: true }) }),
    plugin("@a/good"),
  ]), ["@a/good"]);
});

test("official plugins come first, then the ones installed most, three at most", () => {
  const plugins = [plugin("@a/few", { stats: { installs: 3 } }), plugin("@a/many", { stats: { installs: 900 } }), plugin("@a/some", { stats: { installs: 40 } }), plugin("@fuyu/one")];
  assert.deepEqual(suggested(plugins), ["@fuyu/one", "@a/many", "@a/some"]);
});
