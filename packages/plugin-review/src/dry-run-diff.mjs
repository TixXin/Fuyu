export const DRY_RUN_KINDS = ["services", "network", "files", "programs"];
export const APPLY_LIMITS = { startup: { yellowMs: 30, redMs: 100 }, lazy: { yellowMs: 500, redMs: null } };
const FLAGGED = { network: "连的地址", files: "碰的自己目录以外的文件", programs: "运行的程序" };

function namesOf(result, kind) {
  const entries = result?.access?.kinds?.[kind];
  return Array.isArray(entries) ? entries.filter((entry) => typeof entry?.name === "string") : [];
}

function firstLine(text) {
  return String(text ?? "").split("\n").find((line) => line.trim()) ?? "";
}

function applyChecks(next, add) {
  if (typeof next.applyMs !== "number") return;
  const limits = next.lazy ? APPLY_LIMITS.lazy : APPLY_LIMITS.startup;
  const detail = `${Math.round(next.applyMs)} ms`;
  if (limits.redMs !== null && next.applyMs > limits.redMs) add("red", "dryRun", `和浮屿一起启动的插件，apply 超过 ${limits.redMs} ms：会拖慢启动，市场不收；把重活挪到第一次用到时，或写 fuyu.activation 按需启动`, { detail });
  else if (next.applyMs > limits.yellowMs) add("yellow", "dryRun", next.lazy ? `按需启动的插件，apply 超过 ${limits.yellowMs} ms：第一次用到它时要等这么久` : `和浮屿一起启动的插件，apply 超过 ${limits.yellowMs} ms：会拖慢启动`, { detail });
}

export function compareDryRuns(previous, next, add) {
  if (!next) return null;
  const firstRelease = !previous;
  const used = {};
  const added = {};
  for (const kind of DRY_RUN_KINDS) {
    const before = new Set(namesOf(previous, kind).map((entry) => entry.name));
    const now = namesOf(next, kind);
    used[kind] = now.map((entry) => entry.name).sort();
    const fresh = now.filter((entry) => !before.has(entry.name));
    added[kind] = fresh.map((entry) => entry.name).sort();
    if (!FLAGGED[kind]) continue;
    for (const entry of fresh) {
      const label = `试运行时${firstRelease ? "" : "新"}${FLAGGED[kind]}${entry.undeclared ? "，没在 fuyu.network 里声明" : ""}`;
      const modes = kind === "files" && Array.isArray(entry.detail) ? entry.detail.join(" / ") : "";
      add("yellow", "dryRun", label, { detail: modes ? `${entry.name}（${modes}）` : entry.name });
    }
  }
  if (next.state !== "running") add("yellow", "dryRun", "试运行时插件没有跑起来", { detail: `${next.state}${next.error ? `：${firstLine(next.error)}` : ""}` });
  applyChecks(next, add);
  const recording = next.access?.recording ?? null;
  if (recording && (!recording.files || !recording.programs)) add("info", "dryRun", "试运行用的 Node 记不到文件和程序", { detail: next.node ?? "" });
  return { state: next.state, lazy: next.lazy === true, error: next.error ? firstLine(next.error) : null, applyMs: typeof next.applyMs === "number" ? next.applyMs : null, node: next.node ?? null, compared: !firstRelease, used, added };
}
