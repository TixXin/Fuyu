import type { MarketBatchInstallResult, MarketInspectedPackageBatch } from "@fuyu/plugin-services";

const emptyConfirm = { unreviewed: true, network: [], nodeApis: [], provides: [], replaces: [], slots: [] };

export function mockInspectOfflinePackages(files: { fileName?: string }[]): MarketInspectedPackageBatch {
  if (files.length === 1 && files[0]?.fileName === "fuyu-stock-1.6.2.fuyu") {
    return {
      items: [
        {
          index: 0,
          fileName: "fuyu-stock-1.6.2.fuyu",
          ok: true,
          id: "@fuyu/stock",
          version: "1.6.2",
          sha256: "a".repeat(64),
          signature: {
            status: "missing",
            role: null,
            keyId: null,
            officialScope: true,
            blocked: true,
            reason: "no-market-index",
            problems: ["official package signature cannot be verified without a cached market index"],
          },
          confirmation: emptyConfirm,
          missingDependencies: [],
          satisfiedByBatch: [],
          willInstall: false,
          skipReason: { code: "bad-official-signature", reason: "no-market-index", message: "Official blocked" },
        },
      ],
      order: [],
      installableIds: [],
      missingDependencies: [],
      duplicates: [],
      cycles: [],
      canInstallAll: false,
    };
  }
  const mkOk = (index: number, fileName: string, id: string) => ({
    index,
    fileName,
    ok: true as const,
    id,
    version: "1.0.0",
    sha256: "b".repeat(64),
    signature: { status: "missing" as const, role: null, keyId: null, officialScope: false, blocked: false, problems: [] },
    confirmation: emptyConfirm,
    missingDependencies: [],
    satisfiedByBatch: [],
    willInstall: true,
    skipReason: null,
  });
  return {
    items: [
      mkOk(0, "e125-a.fuyu", "@winreal/e125-a"),
      mkOk(1, "e125-b.fuyu", "@winreal/e125-b"),
      mkOk(2, "e125-c.fuyu", "@winreal/e125-c"),
      {
        ...mkOk(3, "e125-needs-dep.fuyu", "@winreal/e125-needs-dep"),
        missingDependencies: [{ name: "@winreal/e125-missing", range: "^1.0.0", reason: "missing", foundVersion: null }],
        willInstall: false,
        skipReason: { code: "missing-dependency", dependencies: ["@winreal/e125-missing"], message: "Missing dependency" },
      },
    ],
    order: ["@winreal/e125-a", "@winreal/e125-b", "@winreal/e125-c", "@winreal/e125-needs-dep"],
    installableIds: ["@winreal/e125-a", "@winreal/e125-b", "@winreal/e125-c"],
    missingDependencies: [{ plugin: "@winreal/e125-needs-dep", dependency: "@winreal/e125-missing", range: "^1.0.0", reason: "missing", foundVersion: null }],
    duplicates: [],
    cycles: [],
    canInstallAll: false,
  };
}

export function mockInstallOfflinePackages(): MarketBatchInstallResult {
  return {
    installed: [
      { id: "@winreal/e125-a", version: "1.0.0", source: "manual", sha256: "1", confirmation: emptyConfirm, missingDependencies: [] },
      { id: "@winreal/e125-b", version: "1.0.0", source: "manual", sha256: "2", confirmation: emptyConfirm, missingDependencies: [] },
      { id: "@winreal/e125-c", version: "1.0.0", source: "manual", sha256: "3", confirmation: emptyConfirm, missingDependencies: [] },
    ],
    failed: [
      { index: 3, fileName: "e125-needs-dep.fuyu", id: "@winreal/e125-needs-dep", code: "missing-dependency", dependencies: ["@winreal/e125-missing"], message: "Missing dependency" },
    ],
    missingDependencies: [{ plugin: "@winreal/e125-needs-dep", dependency: "@winreal/e125-missing", range: "^1.0.0", reason: "missing", foundVersion: null }],
  };
}
