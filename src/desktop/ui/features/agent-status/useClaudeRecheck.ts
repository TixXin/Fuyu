import { useCallback, useEffect, useMemo, useState } from "react";
import { refreshClaudeUsage } from "../../lib/agent-usage/api";
import { asksClaude } from "../../lib/agent-usage/staleCheck";
import { useBuiltinConfig } from "../plugin-kernel/useBuiltinPlugins";
import { getAgentUsage } from "./api";
import { watchesClaude, withClaudeReread, type ClaudeGap, type ClaudeReread } from "./claudeGap";
import type { AgentUsages } from "./usage";

export function useClaudeReread(usages: AgentUsages) {
  const [last, setLast] = useState<ClaudeReread | null>(null);
  const reread = useCallback(async () => {
    const askedAt = performance.now();
    try {
      const claude = await getAgentUsage();
      setLast((shown) => (shown && shown.askedAt > askedAt ? shown : { claude, askedAt, readAt: Date.now() }));
    } catch (error) {
      console.error("Failed to read the Claude usage again", error);
    }
  }, []);
  const recheck = useCallback(async () => {
    const wait = await refreshClaudeUsage().catch((error: unknown) => {
      console.error("Failed to check the Claude usage again", error);
      return null;
    });
    await reread();
    return wait;
  }, [reread]);
  const shown = useMemo(() => withClaudeReread(usages, last), [usages, last]);
  return { usages: shown, reread, recheck };
}

export function useClaudeWatch(gap: ClaudeGap | null, reread: () => Promise<void>) {
  const watching = watchesClaude(gap, asksClaude(useBuiltinConfig("claude-usage")));
  useEffect(() => {
    if (!watching) return;
    const look = () => void reread();
    look();
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, [watching, reread]);
}
