import { useEffect, useRef, useState } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { AGENT_USAGE_SOURCES, type AgentUsageSource } from "./agentSettings";
import { getAgentCost, getAgentUsage, getAntigravityUsage, getCodexUsage, getCursorUsage, getHoverUsage, getPlanUsage, type AgentUsage, type HoverUsage } from "./api";
import { useOfficialResetSettings } from "./reset-feed/useOfficialResetSettings";
import { CREDIT_SOURCES, EMPTY_USAGES, type AgentUsages, type OtherSource } from "./usage";

const REFRESH_MS = 30_000;

const OTHER_READERS: Record<OtherSource, () => Promise<AgentUsage>> = {
  antigravity: () => getAntigravityUsage(false),
  cursor: getCursorUsage,
  glm: () => getPlanUsage("glm"),
  kimi: () => getPlanUsage("kimi"),
};

function logged<T>(what: string, read: () => Promise<T>): Promise<T | null> {
  return read().catch((error: unknown) => {
    console.error(`Failed to read the ${what} usage`, error);
    return null;
  });
}

async function readUsages(sources: readonly AgentUsageSource[], withCost: boolean, askCodexOpenai: boolean): Promise<AgentUsages> {
  const others = (Object.keys(OTHER_READERS) as OtherSource[]).filter((source) => sources.includes(source));
  const credits = CREDIT_SOURCES.filter((source) => sources.includes(source));
  const claudeAskedAt = performance.now();
  const [claude, codex, otherValues, creditValues, cost] = await Promise.all([
    sources.includes("claudeCode") ? logged("Claude", getAgentUsage) : null,
    sources.includes("codex") ? logged("Codex", () => getCodexUsage(askCodexOpenai ? { askOpenai: true } : undefined)) : null,
    Promise.all(others.map((source) => logged(source, OTHER_READERS[source]))),
    Promise.all(credits.map((source) => logged<HoverUsage>(source, () => getHoverUsage(source)))),
    withCost ? logged("cost", getAgentCost) : null,
  ]);
  const result: AgentUsages = { claude: claude ?? null, codex: codex ?? null, others: {}, credits: {}, cost: cost ?? null, readAt: Date.now(), claudeAskedAt };
  others.forEach((source, index) => {
    const usage = otherValues[index];
    if (usage) result.others[source] = usage;
  });
  credits.forEach((source, index) => {
    const usage = creditValues[index];
    if (usage) result.credits[source] = usage;
  });
  return result;
}

export function useAgentUsages(enabled: boolean, sources: readonly AgentUsageSource[] = AGENT_USAGE_SOURCES, withCost = true, active = true): AgentUsages {
  const [usages, setUsages] = useState<AgentUsages>(EMPTY_USAGES);
  const [resetSettings] = useOfficialResetSettings();
  const askCodexOpenai = resetSettings.codexOfficialUsage;
  const key = sources.join(",");
  const readAt = useRef(0);
  const readConfig = useRef("");
  const config = `${key}|${withCost}|${askCodexOpenai}`;

  useEffect(() => {
    if (!enabled || !key) {
      readAt.current = 0;
      readConfig.current = "";
      setUsages(EMPTY_USAGES);
      return;
    }
    const fresh = readAt.current > 0 && readConfig.current === config;
    if (!active && fresh) return;
    let cancelled = false;
    const wanted = key.split(",") as AgentUsageSource[];
    const refresh = () => {
      void readUsages(wanted, withCost, askCodexOpenai).then((next) => {
        if (cancelled) return;
        readAt.current = next.readAt;
        readConfig.current = config;
        setUsages(next);
      });
    };
    if (!active) {
      refresh();
      return () => {
        cancelled = true;
      };
    }
    if (!fresh || Date.now() - readAt.current >= REFRESH_MS) refresh();
    const stop = visibilityInterval(refresh, REFRESH_MS);
    return () => {
      cancelled = true;
      stop();
    };
  }, [enabled, key, withCost, askCodexOpenai, active, config]);

  return usages;
}
