import { useCallback, useEffect } from "react";
import { refreshClaudeUsage } from "../../lib/agent-usage/api";
import type { ClaudeRecheck } from "./claudeGap";

export function useClaudeRecheck(how: ClaudeRecheck, onDone: () => void) {
  const ask = useCallback(
    () => refreshClaudeUsage()
      .catch((error: unknown) => console.error("Failed to check the Claude usage again", error))
      .then(onDone),
    [onDone],
  );
  useEffect(() => {
    if (how === "none") return;
    const recheck = () => (how === "ask" ? void ask() : onDone());
    if (how === "ask") recheck();
    window.addEventListener("focus", recheck);
    return () => window.removeEventListener("focus", recheck);
  }, [how, ask, onDone]);
  return ask;
}
