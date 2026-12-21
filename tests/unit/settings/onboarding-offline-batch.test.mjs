import assert from "node:assert/strict";
import { test } from "node:test";
import {
  summarizeBatchInstallResult,
  summarizeOfflineBatch,
} from "../../../src/desktop/ui/windows/onboarding/offlineBatchSummary.ts";

function okItem(overrides = {}) {
  return {
    index: 0,
    fileName: "pkg.fuyu",
    ok: true,
    id: "@someone/pkg",
    version: "1.0.0",
    sha256: "a".repeat(64),
    signature: {
      status: "missing",
      role: null,
      keyId: null,
      officialScope: false,
      blocked: false,
      problems: [],
    },
    confirmation: {
      unreviewed: true,
      network: [],
      nodeApis: [],
      provides: [],
      replaces: [],
      slots: [],
    },
    missingDependencies: [],
    satisfiedByBatch: [],
    ...overrides,
  };
}

test("summarizeOfflineBatch excludes missing-dependency, transitive, duplicate, cyclic, and blocked official packages from installable count", () => {
  const batch = {
    items: [
      okItem({ index: 0, fileName: "a.fuyu", id: "@winreal/pkg-a", willInstall: true, skipReason: null }),
      okItem({ index: 1, fileName: "b.fuyu", id: "@winreal/pkg-b", willInstall: true, skipReason: null }),
      okItem({ index: 2, fileName: "c.fuyu", id: "@winreal/pkg-c", willInstall: true, skipReason: null }),
      okItem({
        index: 3,
        fileName: "needs-dep.fuyu",
        id: "@winreal/needs-dep",
        missingDependencies: [{ name: "@winreal/e125-missing", range: "^1.0.0", reason: "missing", foundVersion: null }],
        willInstall: false,
        skipReason: {
          code: "missing-dependency",
          dependencies: ["@winreal/e125-missing"],
          message: "Missing required dependencies",
        },
      }),
      okItem({
        index: 4,
        fileName: "depends-on-missing.fuyu",
        id: "@winreal/depends-on-missing",
        satisfiedByBatch: ["@winreal/needs-dep"],
        willInstall: false,
        skipReason: {
          code: "missing-dependency",
          reason: "dependency-excluded",
          dependencies: ["@winreal/needs-dep"],
          message: "Required dependency excluded",
        },
      }),
      okItem({
        index: 5,
        fileName: "official.fuyu",
        id: "@fuyu/stock",
        signature: {
          status: "missing",
          role: null,
          keyId: null,
          officialScope: true,
          blocked: true,
          reason: "no-market-index",
          problems: ["official package signature cannot be verified without a cached market index"],
        },
        willInstall: false,
        skipReason: {
          code: "bad-official-signature",
          reason: "no-market-index",
          message: "Official plugin blocked",
        },
      }),
    ],
    order: ["@winreal/pkg-a", "@winreal/pkg-b", "@winreal/pkg-c", "@winreal/needs-dep", "@winreal/depends-on-missing"],
    installableIds: ["@winreal/pkg-a", "@winreal/pkg-b", "@winreal/pkg-c"],
    missingDependencies: [{ plugin: "@winreal/needs-dep", dependency: "@winreal/e125-missing", range: "^1.0.0", reason: "missing", foundVersion: null }],
    duplicates: [],
    cycles: [],
    canInstallAll: false,
  };

  const summary = summarizeOfflineBatch(batch);
  assert.equal(summary.installable.length, 3);
  assert.deepEqual(summary.installable.map((item) => item.id), ["@winreal/pkg-a", "@winreal/pkg-b", "@winreal/pkg-c"]);
  assert.equal(summary.skipped.length, 3);
  assert.equal(summary.hasOfficialNoIndex, true);
  assert.equal(summary.skipped[0].skip?.kind, "missing-deps");
  assert.deepEqual(summary.skipped[0].skip?.dependencies, ["@winreal/e125-missing"]);
  assert.equal(summary.skipped[1].skip?.kind, "excluded-deps");
  assert.deepEqual(summary.skipped[1].skip?.dependencies, ["@winreal/needs-dep"]);
  assert.equal(summary.skipped[2].skip?.kind, "official-no-index");
});

test("summarizeOfflineBatch derives accurate counts even without backend willInstall hints", () => {
  const batch = {
    items: [
      okItem({ index: 0, fileName: "ok.fuyu", id: "@someone/ok" }),
      okItem({ index: 1, fileName: "ok-dup.fuyu", id: "@someone/ok" }),
      okItem({
        index: 2,
        fileName: "missing.fuyu",
        id: "@someone/missing",
        missingDependencies: [{ name: "@someone/base", range: "^1.0.0", reason: "missing", foundVersion: null }],
      }),
      okItem({
        index: 3,
        fileName: "child.fuyu",
        id: "@someone/child",
        satisfiedByBatch: ["@someone/missing"],
      }),
      okItem({ index: 4, fileName: "cyc.fuyu", id: "@someone/cyc" }),
      { index: 5, fileName: "broken.fuyu", ok: false, code: "invalid-package", message: "corrupt zip" },
    ],
    order: ["@someone/ok", "@someone/missing", "@someone/child"],
    missingDependencies: [{ plugin: "@someone/missing", dependency: "@someone/base", range: "^1.0.0", reason: "missing", foundVersion: null }],
    duplicates: [{ id: "@someone/ok", indices: [0, 1] }],
    cycles: [["@someone/cyc"]],
    canInstallAll: false,
  };

  const summary = summarizeOfflineBatch(batch);
  assert.deepEqual(summary.installable.map((item) => item.id), ["@someone/ok"]);
  assert.deepEqual(
    summary.skipped.map((item) => [item.fileName, item.skip?.kind]),
    [
      ["ok-dup.fuyu", "duplicate"],
      ["missing.fuyu", "missing-deps"],
      ["child.fuyu", "excluded-deps"],
      ["cyc.fuyu", "circular"],
      ["broken.fuyu", "invalid"],
    ],
  );
  assert.equal(summary.hasOfficialNoIndex, false);
});

test("summarizeBatchInstallResult names failed packages and classifies their reasons", () => {
  const result = {
    installed: [
      { id: "@winreal/a", version: "1.0.0", source: "manual", sha256: "1", confirmation: { unreviewed: true, network: [], nodeApis: [], provides: [], replaces: [], slots: [] }, missingDependencies: [] },
      { id: "@winreal/b", version: "1.0.0", source: "manual", sha256: "2", confirmation: { unreviewed: true, network: [], nodeApis: [], provides: [], replaces: [], slots: [] }, missingDependencies: [] },
      { id: "@winreal/c", version: "1.0.0", source: "manual", sha256: "3", confirmation: { unreviewed: true, network: [], nodeApis: [], provides: [], replaces: [], slots: [] }, missingDependencies: [] },
    ],
    failed: [
      { index: 3, fileName: "d.fuyu", id: "@winreal/d", code: "missing-dependency", message: "Missing required dependencies" },
      { index: 4, fileName: "stock.fuyu", id: "@fuyu/stock", code: "bad-official-signature", reason: "no-market-index", message: "Official blocked" },
      { index: 5, fileName: "corrupt.fuyu", code: "invalid-package", message: "not a zip" },
    ],
    missingDependencies: [{ plugin: "@winreal/d", dependency: "@winreal/e125-missing", range: "^1.0.0", reason: "missing", foundVersion: null }],
  };

  const summary = summarizeBatchInstallResult(result);
  assert.equal(summary.installedCount, 3);
  assert.equal(summary.failedCount, 3);
  assert.deepEqual(summary.failedLabels, ["@winreal/d", "@fuyu/stock", "corrupt.fuyu"]);
  assert.equal(summary.hasOfficialNoIndex, true);
  assert.deepEqual(summary.failedItems[0].skip.dependencies, ["@winreal/e125-missing"]);
  assert.equal(summary.failedItems[1].skip.kind, "official-no-index");
  assert.equal(summary.failedItems[2].skip.kind, "invalid");
});

test("summarizeOfflineBatch and summarizeBatchInstallResult classify revoked packages and missing/stale revocation lists", () => {
  const batch = {
    items: [
      okItem({ index: 0, fileName: "good.fuyu", id: "@someone/good", willInstall: true, skipReason: null }),
      okItem({
        index: 1,
        fileName: "revoked.fuyu",
        id: "@fuyu/bad",
        revocation: { level: "disable", reasons: [{ "zh-CN": "安全漏洞", en: "Security flaw" }] },
        willInstall: false,
        skipReason: {
          code: "revoked",
          message: "@fuyu/bad@1.0.0 has been revoked and cannot be installed",
          reasons: [{ "zh-CN": "安全漏洞", en: "Security flaw" }],
        },
      }),
      okItem({
        index: 2,
        fileName: "no-rev.fuyu",
        id: "@fuyu/stock",
        signature: {
          status: "missing",
          role: null,
          keyId: null,
          officialScope: true,
          blocked: true,
          reason: "revocations-missing",
          problems: ["cached revocation list is missing"],
        },
        willInstall: false,
        skipReason: {
          code: "bad-official-signature",
          reason: "revocations-missing",
          message: "Official blocked",
        },
      }),
      okItem({
        index: 3,
        fileName: "stale-rev.fuyu",
        id: "@fuyu/weather",
        signature: {
          status: "missing",
          role: null,
          keyId: null,
          officialScope: true,
          blocked: true,
          reason: "revocations-stale",
          problems: ["cached revocation list has expired"],
        },
        willInstall: false,
        skipReason: {
          code: "bad-official-signature",
          reason: "revocations-stale",
          message: "Official blocked",
        },
      }),
    ],
    order: ["@someone/good"],
    installableIds: ["@someone/good"],
    missingDependencies: [],
    duplicates: [],
    cycles: [],
    canInstallAll: false,
  };

  const summary = summarizeOfflineBatch(batch);
  assert.deepEqual(summary.installable.map((item) => item.id), ["@someone/good"]);
  assert.equal(summary.hasOfficialNoIndex, false);
  assert.equal(summary.hasOfficialRevocationIssue, true);
  assert.equal(summary.skipped[0].skip?.kind, "revoked");
  assert.deepEqual(summary.skipped[0].skip?.reasons, [{ "zh-CN": "安全漏洞", en: "Security flaw" }]);
  assert.equal(summary.skipped[1].skip?.kind, "official-revocations-missing");
  assert.equal(summary.skipped[2].skip?.kind, "official-revocations-stale");

  const fallbackBatch = {
    ...batch,
    items: batch.items.map(({ willInstall: _w, skipReason: _s, ...rest }) => rest),
  };
  const fallbackSummary = summarizeOfflineBatch(fallbackBatch);
  assert.deepEqual(fallbackSummary.installable.map((item) => item.id), ["@someone/good"]);
  assert.deepEqual(
    fallbackSummary.skipped.map((item) => item.skip?.kind),
    ["revoked", "official-revocations-missing", "official-revocations-stale"],
  );

  const installRes = summarizeBatchInstallResult({
    installed: [],
    failed: [
      { index: 0, fileName: "revoked.fuyu", id: "@fuyu/bad", code: "revoked", message: "revoked", reasons: [{ "zh-CN": "安全漏洞", en: "Security flaw" }] },
      { index: 1, fileName: "stale.fuyu", id: "@fuyu/weather", code: "bad-official-signature", reason: "revocations-stale", message: "stale" },
    ],
    missingDependencies: [],
  });
  assert.equal(installRes.hasOfficialRevocationIssue, true);
  assert.equal(installRes.failedItems[0].skip.kind, "revoked");
  assert.equal(installRes.failedItems[1].skip.kind, "official-revocations-stale");
});

test("an import that replaces a plugin signed by someone else is flagged in the list", () => {
  const replaced = okItem({ index: 0, fileName: "tool.fuyu", id: "@alice/tool" });
  replaced.confirmation = { ...replaced.confirmation, signerChanged: true };
  const summary = summarizeOfflineBatch({
    items: [replaced, okItem({ index: 1, fileName: "new.fuyu", id: "@alice/new" })],
    order: ["@alice/tool", "@alice/new"],
    missingDependencies: [],
    duplicates: [],
    cycles: [],
    canInstallAll: true,
  });
  assert.deepEqual(summary.installable.map((item) => [item.id, item.signerChanged]), [["@alice/tool", true], ["@alice/new", false]]);
});
