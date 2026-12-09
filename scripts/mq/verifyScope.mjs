import { classifyCiScope } from "../ci/scope.mjs";

function candidateBase(record, step, sha, isAncestor) {
  if (!record) return null;
  if (record.sha && record.sha !== sha && record.passed?.[step] && isAncestor(record.sha, sha)) {
    return record.passed[step].sha || record.sha;
  }
  const history = Array.isArray(record.verifiedHistory) ? record.verifiedHistory : [];
  for (const entry of history) {
    if (entry?.sha && entry.sha !== sha && isAncestor(entry.sha, sha)) {
      return entry.sha;
    }
  }
  return null;
}

export function planIncrementalSteps({
  previous,
  sha,
  requestedSteps,
  explicitOnly = false,
  pages = [],
  full = false,
  isAncestor,
  diffFiles,
  root,
}) {
  if (full || explicitOnly || pages.length > 0 || !previous) {
    return { runSteps: requestedSteps, carried: {} };
  }
  const carried = {};
  const scopeCache = new Map();
  const scopeFrom = (baseSha) => {
    if (!scopeCache.has(baseSha)) {
      const files = diffFiles(baseSha, sha);
      scopeCache.set(baseSha, classifyCiScope(files, { root }));
    }
    return scopeCache.get(baseSha);
  };
  for (const [step, flag] of [["exe", "rust"], ["regression", "regression"]]) {
    if (!requestedSteps.includes(step)) continue;
    const baseSha = candidateBase(previous, step, sha, isAncestor);
    if (!baseSha) continue;
    const scope = scopeFrom(baseSha);
    if (!scope[flag]) {
      carried[step] = baseSha;
    }
  }
  const runSteps = requestedSteps.filter((step) => !carried[step]);
  return { runSteps, carried };
}

export function suggestBisect(commits) {
  if (!Array.isArray(commits) || commits.length < 2) return null;
  const midIndex = Math.floor((commits.length - 1) / 2);
  return {
    count: commits.length,
    first: commits[0],
    last: commits[commits.length - 1],
    midpoint: commits[midIndex],
  };
}
