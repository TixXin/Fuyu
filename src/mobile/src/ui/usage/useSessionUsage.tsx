import { useMemo, useState, type ReactNode } from "react";
import {
  detectSessionQuotaStop,
  findProviderUsage,
  latestTranscriptErrorText,
  shouldShowSessionUsageBadge,
} from "../../core/agentUsage.ts";
import type { Message } from "../session/MessageView.tsx";
import { SessionQuotaBadge } from "./SessionQuotaBadge.tsx";
import { SessionQuotaBanner } from "./SessionQuotaBanner.tsx";
import { UsageDetailModal } from "./UsageDetailModal.tsx";
import { useAgentUsage } from "./useAgentUsage.ts";

export type SessionUsageUi = {
  headerRight: ReactNode;
  banner: ReactNode;
  modal: ReactNode;
};

export function useSessionUsage(input: {
  desktopId: string | null;
  online: boolean;
  about: { methods?: readonly string[] } | null | undefined;
  provider: string;
  agent: string;
  light: string | null | undefined;
  lastReply?: string | null;
  messages: readonly Message[] | null;
}): SessionUsageUi {
  const [open, setOpen] = useState(false);
  const { data, refreshing, reload } = useAgentUsage(input.online, input.about, input.desktopId);
  const providerUsage = useMemo(() => findProviderUsage(data, input.provider), [data, input.provider]);
  const badge = useMemo(() => shouldShowSessionUsageBadge(providerUsage), [providerUsage]);
  const lastErrorText = useMemo(() => latestTranscriptErrorText(input.messages), [input.messages]);
  const stop = useMemo(
    () =>
      detectSessionQuotaStop({
        light: input.light,
        provider: input.provider,
        usage: providerUsage,
        lastErrorText,
        lastReply: input.lastReply,
      }),
    [input.light, input.provider, providerUsage, lastErrorText, input.lastReply],
  );
  const agents = data?.agents ?? [];
  const openDetail = () => setOpen(true);

  return {
    headerRight: badge ? <SessionQuotaBadge agent={input.agent} badge={badge} onPress={openDetail} /> : null,
    banner: stop ? (
      <SessionQuotaBanner
        agent={input.agent}
        stop={stop}
        onViewDetail={agents.length > 0 ? openDetail : undefined}
      />
    ) : null,
    modal: (
      <UsageDetailModal
        open={open}
        agents={agents}
        focusProvider={input.provider}
        refreshing={refreshing}
        onRefresh={() => void reload()}
        onClose={() => setOpen(false)}
      />
    ),
  };
}
