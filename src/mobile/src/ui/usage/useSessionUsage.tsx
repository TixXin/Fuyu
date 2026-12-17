import { useMemo, useState, type ReactNode } from "react";
import {
  detectSessionStopNotice,
  findProviderUsage,
  latestTranscriptErrorText,
  shouldShowSessionUsageBadge,
} from "../../core/agentUsage.ts";
import { shouldShowHeaderQuotaBadge } from "../../core/agentUsageExtra.ts";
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
  failureReason?: string | null;
  lastReply?: string | null;
  messages: readonly Message[] | null;
}): SessionUsageUi {
  const [open, setOpen] = useState(false);
  const { data, error, refreshing, reload } = useAgentUsage(input.online, input.about, input.desktopId);
  const warnPercent = data?.prefs?.warnPercent;
  const providerUsage = useMemo(() => findProviderUsage(data, input.provider), [data, input.provider]);
  const badge = useMemo(() => shouldShowSessionUsageBadge(providerUsage, warnPercent), [providerUsage, warnPercent]);
  const lastErrorText = useMemo(() => latestTranscriptErrorText(input.messages), [input.messages]);
  const notice = useMemo(
    () =>
      detectSessionStopNotice({
        light: input.light,
        provider: input.provider,
        usage: providerUsage,
        failureReason: input.failureReason,
        lastErrorText,
        lastReply: input.lastReply,
      }),
    [input.light, input.provider, providerUsage, input.failureReason, lastErrorText, input.lastReply],
  );
  const agents = data?.agents ?? [];
  const openDetail = () => setOpen(true);

  return {
    headerRight: shouldShowHeaderQuotaBadge(badge, notice) && badge ? <SessionQuotaBadge agent={input.agent} badge={badge} onPress={openDetail} /> : null,
    banner: notice ? (
      <SessionQuotaBanner
        agent={input.agent}
        notice={notice}
        onViewDetail={agents.length > 0 ? openDetail : undefined}
      />
    ) : null,
    modal: (
      <UsageDetailModal
        open={open}
        agents={agents}
        desktopPrefs={data?.prefs}
        focusProvider={input.provider}
        refreshing={refreshing}
        refreshError={error}
        onRefresh={() => void reload(true)}
        onClose={() => setOpen(false)}
      />
    ),
  };
}
