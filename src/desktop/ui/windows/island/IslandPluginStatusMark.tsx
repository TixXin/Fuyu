import type { IslandStatusContribution } from "../../features/plugin-kernel/islandContributions";

export function IslandPluginStatusMark({ status }: { status: IslandStatusContribution | null }) {
  if (!status?.plugin) return null;
  const dotClass = [
    "island__plugin-status-dot",
    `island__pulse--agent-${status.state}`,
    status.blink ? "island__pulse--plugin-blink" : "",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <span
      className="island__plugin-status-mark"
      role="status"
      data-status-source="plugin"
      data-status-plugin={status.plugin}
      data-status-blink={status.blink ? "true" : undefined}
      title={status.label}
      aria-label={status.label}
    >
      <span className={dotClass} aria-hidden="true" />
    </span>
  );
}
