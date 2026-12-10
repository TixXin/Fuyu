import { useCallback, useEffect, useMemo, type Dispatch, type SetStateAction } from "react";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";
import { ISLAND_SIDE_ROW_HEIGHT, type IslandContribution } from "../../plugin-kernel/islandContributions";
import { useIslandDecor } from "../../plugin-kernel/islandDecor";
import type { IslandHost } from "../../plugin-kernel/islandHost";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandAction, useIslandContributed, useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { useTextRanks } from "../../plugin-kernel/useTextRanks";
import type { AgentSessionSummary } from "../api";
import { AGENT_POPUP_LIST_SAVING, getAgentAlertExpandedHeight } from "../islandLayout";
import { sessionName } from "../session";
import { useAgentHooksAutoSetup } from "../useAgentHooksAutoSetup";
import { useFullscreenAgentAlerts } from "../useFullscreenAgentAlerts";
import { useAgentIndicator } from "../useAgentIndicator";
import { useIslandAgentAlerts } from "../useIslandAgentAlerts";
import { useIslandAgents } from "../useIslandAgents";
import { useNextWaitingJump } from "../useNextWaitingJump";
import { useQuotaAlert } from "../useQuotaAlert";
import { useOfficialResetFeed } from "../reset-feed/useOfficialResetFeed";
import { usePersonalResetAlerts } from "../reset-feed/useWindowResetSubs";
import { useTideRecorder } from "../useAgentTide";
import { demoAgentSessions } from "./demo";
import { agentFeed, agentFeedOf, announceAgentsChanged } from "./agentFeed";
import { useAgentGlow } from "./agentGlow";
import { shouldKeepAwakeForAgents } from "../keep-awake/model";
import { useAgentKeepAwakeSync, useKeepAwakeState } from "../keep-awake/useKeepAwake";
import { agentLineContribution, pickAgentSession } from "./agentLine";
import { agentArrange, agentKeepAwake, agentLine, agentPage, agentShell, quotaAlertState, type AgentArrange } from "./islandState";
import { OWNER } from "./owner.ts";
import { OPEN_AGENTS_ACTION } from "./widgets.ts";

type RunnerProps = {
  mode: string;
  isTucked: boolean;
  quiet: boolean;
  page: string;
  settings: IslandSettings;
  setSettings: Dispatch<SetStateAction<IslandSettings>>;
  features: { agents: boolean };
  demo: { active: boolean; startedAt: number };
  openIslandPage: (page: "agents") => void;
  collapseIsland: () => void;
  host: IslandHost;
};

const NO_SESSIONS: AgentSessionSummary[] = [];
const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");

function AgentRunner({ mode, isTucked, quiet, page, settings, setSettings, features, demo, openIslandPage, collapseIsland, host }: RunnerProps) {
  const t = useTranslation();
  const demoSessions = useMemo(() => (demo.active ? demoAgentSessions(t.onboarding.demo, demo.startedAt) : NO_SESSIONS), [demo.active, demo.startedAt, t]);
  const { agentStatus, agentSessions, listedAgentSessions, activeAgentSessionCount, unseenAgentSessions, agentRemoval, agentSession, agentInterjection, agentActivity, agentOthers, agentUsages } =
    useIslandAgents(settings, demoSessions);
  useTideRecorder(agentSessions, features.agents && settings.agentStatusEnabled && !demo.active);
  const openAgentPage = useCallback(() => openIslandPage("agents"), [openIslandPage]);
  useNextWaitingJump({ sessions: listedAgentSessions, unseen: unseenAgentSessions, enabled: features.agents && settings.agentStatusEnabled && !demo.active, openAgentPage });
  const budgetOn = settings.agentStatusEnabled && !demo.active;
  const budgets = useMemo(() => ({ day: budgetOn ? settings.agentCostBudgetDaily : 0, week: budgetOn ? settings.agentCostBudgetWeekly : 0 }), [budgetOn, settings.agentCostBudgetDaily, settings.agentCostBudgetWeekly]);
  const { alert: quotaAlert, showOfficialReset, showWindowAlert } = useQuotaAlert(agentUsages, settings.agentStatusEnabled ? settings.agentQuotaAlertPercent : 0, {
    quiet,
    canPopUp: !quiet && mode === "collapsed" && !isTucked,
    budgets,
  });
  const officialResetFeed = useOfficialResetFeed({
    enabled: features.agents && settings.agentStatusEnabled && !demo.active,
    hiddenProviders: settings.agentHiddenProviders,
    quiet,
    onEvent: showOfficialReset,
  });
  usePersonalResetAlerts({
    enabled: features.agents && settings.agentStatusEnabled && !demo.active,
    usages: agentUsages,
    hiddenProviders: settings.agentHiddenProviders,
    quiet,
    onWindowAlert: showWindowAlert,
    onCreditEvent: showOfficialReset,
  });
  const { alertedSession, alertedStack, recentNotices, recallRecent, dismissRecent, clearRecent, approvals, agentCardHeight, alertPopup, alertWide, alertWidth, alertResizable, expandedReading } = useIslandAgentAlerts({
    sessions: agentSessions,
    unseen: unseenAgentSessions.keys,
    settings,
    enabled: features.agents && !quiet,
    mode,
    page,
    openIslandPage,
    collapseIsland,
    host,
  });
  const hasPendingApproval = approvals.current !== null && !approvals.receipt;
  const pendingApprovalCount = hasPendingApproval ? 1 + approvals.queued : 0;
  const badgeCount = Math.max(activeAgentSessionCount, pendingApprovalCount);
  const { agentVisualState, agentStatusLabel } = useAgentIndicator(agentStatus, settings, badgeCount, t, hasPendingApproval);
  useAgentHooksAutoSetup(features.agents && !demo.active, {
    hidden: settings.agentHiddenProviders,
    install: settings.agentHooksAutoInstall,
    update: settings.agentHooksAutoUpdate,
    t,
  });
  const openAgents = useCallback(() => openIslandPage("agents"), [openIslandPage]);
  useFullscreenAgentAlerts(features.agents && settings.agentStatusEnabled && !demo.active, agentSessions, settings, openAgents);
  const feed = useMemo(() => agentFeedOf(agentSessions, listedAgentSessions, unseenAgentSessions.keys, agentOthers), [agentSessions, listedAgentSessions, unseenAgentSessions.keys, agentOthers]);
  agentFeed.useProvide(feed);
  useIslandAction(OPEN_AGENTS_ACTION, features.agents ? () => openIslandPage("agents") : null);
  useEffect(() => announceAgentsChanged(feed), [feed]);
  agentPage.useProvide(useMemo(
    () => ({ sessions: listedAgentSessions, unseen: unseenAgentSessions, removal: agentRemoval, usages: agentUsages, officialResetFeed, alerted: alertedSession, alertedStack, recentNotices, recallRecent, dismissRecent, clearRecent, approvals }),
    [listedAgentSessions, unseenAgentSessions, agentRemoval, agentUsages, officialResetFeed, alertedSession, alertedStack, recentNotices, recallRecent, dismissRecent, clearRecent, approvals],
  ));
  quotaAlertState.useProvide(quotaAlert);
  const arrangeChange = useCallback<AgentArrange["onChange"]>((patch) => setSettings((current) => ({ ...current, ...patch })), [setSettings]);
  agentArrange.useProvide(useMemo(() => ({ view: settings.agentSessionView, sort: settings.agentSessionSort, group: settings.agentSessionGroup, onChange: arrangeChange }), [settings.agentSessionView, settings.agentSessionSort, settings.agentSessionGroup, arrangeChange]));
  const keepAwakeState = useKeepAwakeState();
  const keepAwakeAgentActive = shouldKeepAwakeForAgents(
    agentSessions,
    features.agents && settings.agentStatusEnabled && settings.agentKeepAwake && !demo.active,
    approvals.current !== null,
  );
  useAgentKeepAwakeSync(keepAwakeAgentActive, settings.agentKeepAwakeDisplay);
  const toggleKeepAwakeAuto = useCallback((next: boolean) => setSettings((current) => ({ ...current, agentKeepAwake: next })), [setSettings]);
  const toggleKeepAwakeDisplay = useCallback((next: boolean) => setSettings((current) => ({ ...current, agentKeepAwakeDisplay: next })), [setSettings]);
  agentKeepAwake.useProvide(useMemo(() => ({
    snapshot: keepAwakeState.snapshot,
    now: keepAwakeState.now,
    autoEnabled: settings.agentKeepAwake,
    keepDisplay: settings.agentKeepAwakeDisplay,
    onManualChange: keepAwakeState.setManual,
    onToggleAuto: toggleKeepAwakeAuto,
    onToggleDisplay: toggleKeepAwakeDisplay,
  }), [keepAwakeState.snapshot, keepAwakeState.now, keepAwakeState.setManual, settings.agentKeepAwake, settings.agentKeepAwakeDisplay, toggleKeepAwakeAuto, toggleKeepAwakeDisplay]));
  agentShell.useProvide(useMemo(
    () => ({ sessions: agentSessions, listed: listedAgentSessions, unseenKeys: unseenAgentSessions.keys, activeCount: badgeCount, named: agentSession, interjection: agentInterjection, activity: agentActivity }),
    [agentSessions, listedAgentSessions, unseenAgentSessions.keys, badgeCount, agentSession, agentInterjection, agentActivity],
  ));
  const { lines } = useIslandContributed();
  const iconWidth = useIslandDecor().agentIconWidth ?? 0;
  const ranks = useTextRanks(settings.lyricsIslandPriority);
  const lineSession = pickAgentSession(lines, settings.agentTitleMode, agentSession, agentInterjection, ranks);
  agentLine.useProvide(lineSession);
  const lineWaiting = lineSession !== null && (
    agentSessions.some((session) => session.phase === "waiting" && session.provider === lineSession.provider && sessionName(session).title === lineSession.title) ||
    (agentOthers ?? []).some((other) => other.phase === "waiting" && other.name === lineSession.label && (other.title ?? "").trim() === lineSession.title)
  );
  const line = agentLineContribution(lineSession, lineSession !== null && lineSession === agentInterjection, iconWidth, lineSession ? t.island.agentSession(lineSession.label, lineSession.title) : "", ranks, lineWaiting);
  const waiting = agentSessions.some((session) => session.phase === "waiting") || hasPendingApproval;
  const running = agentSessions.some((session) => session.phase === "running");
  const busy = running || waiting;
  const glow = useAgentGlow(agentSessions, features.agents && settings.agentStatusEnabled && !demo.active, hasPendingApproval);
  const expandedPopupHeight = expandedReading ? Math.max(settings.maxPanelHeight, 520) : (agentCardHeight !== undefined ? getAgentAlertExpandedHeight(agentCardHeight) : undefined);
  const list: IslandContribution[] = [
    { kind: "status", state: agentVisualState, label: agentStatusLabel },
    { kind: "popup", page: "agents", height: expandedPopupHeight, width: alertWidth, resizable: alertResizable, expanded: expandedReading, saving: AGENT_POPUP_LIST_SAVING, open: alertPopup, wide: alertWide, urgent: approvals.current !== null },
  ];
  list.push({ kind: "side", item: "agent", height: ISLAND_SIDE_ROW_HEIGHT });
  if (line) list.push(line);
  if (features.agents) list.push({ kind: "hint", key: "agents.count" });
  if (quotaAlert) list.push({ kind: "alert", item: "quota" });
  if (settings.autoTuckHoldAgent && settings.agentStatusEnabled && waiting) list.push({ kind: "hold", reason: "agent-status.waiting" });
  if (settings.agentStatusEnabled && badgeCount > 0) list.push({ kind: "hint", key: "agent" });
  if (busy) list.push({ kind: "hint", key: "agents.busy" });
  if (glow) list.push(glow);
  if (features.agents && settings.agentStatusEnabled && (activeAgentSessionCount > 0 || waiting || approvals.current !== null)) {
    const topSession =
      agentSessions.find((session) => session.phase === "waiting")
      ?? agentSessions.find((session) => session.phase === "running")
      ?? listedAgentSessions[0]
      ?? null;
    const count = Math.max(activeAgentSessionCount, agentSessions.filter((session) => session.phase === "running" || session.phase === "waiting").length, topSession ? 1 : 0);
    const title = topSession ? sessionName(topSession).title : t.island.sideDock.pageNames.agents;
    const isUrgent = waiting || approvals.current !== null;
    const subtitle = isUrgent
      ? t.island.hoverPreviewCard.agentWaiting(count)
      : running
        ? t.island.hoverPreviewCard.agentRunning(count)
        : t.island.hoverPreviewCard.agentActive(count);
    list.push({
      kind: "hoverCard",
      id: "agent:status",
      category: "agent",
      priority: isUrgent ? 90 : 70,
      urgent: isUrgent,
      page: "agents",
      title,
      subtitle,
      badge: count > 0 ? String(count) : undefined,
      chips: "session-count",
    });
  }
  useIslandContributions(OWNER, "agent-status.island", list);
  return null;
}

runnerSlot.add({ id: "agent-status.runner", component: AgentRunner }, OWNER);
