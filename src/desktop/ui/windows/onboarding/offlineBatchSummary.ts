import type {
  MarketBatchInstallResult,
  MarketBatchSkipReason,
  MarketInspectedPackageBatch,
  MarketInspectedPackageBatchItem,
} from "@fuyu/plugin-services";

export type OfflineBatchSkipKind =
  | "invalid"
  | "official-no-index"
  | "official-blocked"
  | "missing-deps"
  | "excluded-deps"
  | "duplicate"
  | "circular";

export interface OfflineBatchSkipDetail {
  kind: OfflineBatchSkipKind;
  dependencies: string[];
  message: string;
}

export interface OfflineBatchItemPlan {
  index: number;
  fileName: string;
  label: string;
  id: string | null;
  willInstall: boolean;
  skip: OfflineBatchSkipDetail | null;
}

export interface OfflineBatchSummary {
  items: OfflineBatchItemPlan[];
  installable: OfflineBatchItemPlan[];
  skipped: OfflineBatchItemPlan[];
  hasOfficialNoIndex: boolean;
}

export interface OfflineBatchFailedItem {
  index: number;
  fileName: string;
  id: string | null;
  label: string;
  skip: OfflineBatchSkipDetail;
}

export interface OfflineBatchResultSummary {
  installedCount: number;
  failedCount: number;
  failedItems: OfflineBatchFailedItem[];
  failedLabels: string[];
  hasOfficialNoIndex: boolean;
}

function classifySkipReason(skip: MarketBatchSkipReason): OfflineBatchSkipDetail {
  const dependencies = Array.isArray(skip.dependencies) ? [...skip.dependencies] : [];
  if (skip.code === "bad-official-signature") {
    return {
      kind: skip.reason === "no-market-index" ? "official-no-index" : "official-blocked",
      dependencies: [],
      message: skip.message,
    };
  }
  if (skip.code === "duplicate-plugin") {
    return { kind: "duplicate", dependencies: [], message: skip.message };
  }
  if (skip.code === "circular-dependency") {
    return { kind: "circular", dependencies: [], message: skip.message };
  }
  if (skip.code === "missing-dependency") {
    return {
      kind: skip.reason === "dependency-excluded" ? "excluded-deps" : "missing-deps",
      dependencies,
      message: skip.message,
    };
  }
  return { kind: "invalid", dependencies, message: skip.message };
}

function fallbackSkips(batch: MarketInspectedPackageBatch): Map<number, OfflineBatchSkipDetail> {
  const skipped = new Map<number, OfflineBatchSkipDetail>();
  const firstById = new Map<string, Extract<MarketInspectedPackageBatchItem, { ok: true }>>();

  for (const item of batch.items) {
    if (!item.ok) {
      skipped.set(item.index, { kind: "invalid", dependencies: [], message: item.message });
      continue;
    }
    if (item.signature.blocked) {
      skipped.set(item.index, {
        kind: item.signature.reason === "no-market-index" ? "official-no-index" : "official-blocked",
        dependencies: [],
        message: item.signature.problems[0] ?? "",
      });
      continue;
    }
    if (firstById.has(item.id)) {
      skipped.set(item.index, { kind: "duplicate", dependencies: [], message: "" });
      continue;
    }
    firstById.set(item.id, item);
  }

  const orderSet = new Set(batch.order);
  const excludedIds = new Set<string>();
  for (const [id, item] of firstById.entries()) {
    if (!orderSet.has(id)) {
      excludedIds.add(id);
      skipped.set(item.index, { kind: "circular", dependencies: [], message: "" });
    }
  }

  for (const id of batch.order) {
    const item = firstById.get(id);
    if (!item) continue;
    if (item.missingDependencies.length > 0) {
      excludedIds.add(id);
      skipped.set(item.index, {
        kind: "missing-deps",
        dependencies: item.missingDependencies.map((dep) => dep.name),
        message: "",
      });
      continue;
    }
    const droppedDeps = (item.satisfiedByBatch ?? []).filter((dep) => excludedIds.has(dep));
    if (droppedDeps.length > 0) {
      excludedIds.add(id);
      skipped.set(item.index, {
        kind: "excluded-deps",
        dependencies: droppedDeps,
        message: "",
      });
    }
  }

  return skipped;
}

export function summarizeOfflineBatch(batch: MarketInspectedPackageBatch): OfflineBatchSummary {
  const fallback = fallbackSkips(batch);
  const items: OfflineBatchItemPlan[] = batch.items.map((item) => {
    if (!item.ok) {
      return {
        index: item.index,
        fileName: item.fileName,
        label: item.fileName,
        id: null,
        willInstall: false,
        skip: { kind: "invalid", dependencies: [], message: item.message },
      };
    }
    const label = `${item.id}@${item.version}`;
    let skip: OfflineBatchSkipDetail | null = null;
    if (typeof item.willInstall === "boolean") {
      if (!item.willInstall) {
        skip = item.skipReason ? classifySkipReason(item.skipReason) : (fallback.get(item.index) ?? { kind: "invalid", dependencies: [], message: "" });
      }
    } else {
      skip = fallback.get(item.index) ?? null;
    }
    if (skip?.kind === "missing-deps" && skip.dependencies.length === 0 && item.missingDependencies.length > 0) {
      skip = { ...skip, dependencies: item.missingDependencies.map((dep) => dep.name) };
    }
    return {
      index: item.index,
      fileName: item.fileName,
      label,
      id: item.id,
      willInstall: skip === null,
      skip,
    };
  });

  const installable = items.filter((item) => item.willInstall);
  const skipped = items.filter((item) => !item.willInstall);
  const hasOfficialNoIndex = skipped.some((item) => item.skip?.kind === "official-no-index");
  return { items, installable, skipped, hasOfficialNoIndex };
}

export function summarizeBatchInstallResult(result: MarketBatchInstallResult): OfflineBatchResultSummary {
  const missingByPlugin = new Map<string, string[]>();
  for (const dep of result.missingDependencies ?? []) {
    const list = missingByPlugin.get(dep.plugin) ?? [];
    if (!list.includes(dep.dependency)) list.push(dep.dependency);
    missingByPlugin.set(dep.plugin, list);
  }

  const failedItems: OfflineBatchFailedItem[] = result.failed.map((item) => {
    const skip = classifySkipReason({
      code: item.code,
      message: item.message,
      reason: item.reason,
      dependencies: item.dependencies,
    });
    if (skip.kind === "missing-deps" && skip.dependencies.length === 0 && item.id) {
      const fromSummary = missingByPlugin.get(item.id) ?? [];
      if (fromSummary.length > 0) skip.dependencies = [...fromSummary];
    }
    return {
      index: item.index,
      fileName: item.fileName,
      id: item.id ?? null,
      label: item.id ?? item.fileName,
      skip,
    };
  });

  return {
    installedCount: result.installed.length,
    failedCount: failedItems.length,
    failedItems,
    failedLabels: failedItems.map((item) => item.label),
    hasOfficialNoIndex: failedItems.some((item) => item.skip.kind === "official-no-index"),
  };
}
