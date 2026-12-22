import { useTranslation } from "../../i18n";
import { nodeTriedLines } from "./nodeTried.ts";
import type { HostNodeStatus } from "./types.ts";

export function NodeTriedList({ node, className }: { node: HostNodeStatus | null; className?: string }) {
  const lines = nodeTriedLines(useTranslation().common.nodeTried, node);
  if (lines.length === 0) return null;
  return (
    <div className={className} data-node-tried>
      {lines.map((line, index) => (
        <div key={index}>{line}</div>
      ))}
    </div>
  );
}
