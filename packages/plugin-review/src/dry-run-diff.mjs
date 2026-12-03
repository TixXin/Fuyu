export const DRY_RUN_KINDS = ["services", "network", "files", "programs"];
const FLAGGED = { network: "连的地址", files: "碰的自己目录以外的文件", programs: "运行的程序" };

function namesOf(result, kind) {
  const entries = result?.access?.kinds?.[kind];
  return Array.isArray(entries) ? entries.filter((entry) => typeof entry?.name === "string") : [];
}

function firstLine(text) {
  return String(text ?? "").split("\n").find((line) => line.trim()) ?? "";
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
  const recording = next.access?.recording ?? null;
  if (recording && (!recording.files || !recording.programs)) add("info", "dryRun", "试运行用的 Node 记不到文件和程序", { detail: next.node ?? "" });
  return { state: next.state, error: next.error ? firstLine(next.error) : null, applyMs: typeof next.applyMs === "number" ? next.applyMs : null, node: next.node ?? null, compared: !firstRelease, used, added };
}
