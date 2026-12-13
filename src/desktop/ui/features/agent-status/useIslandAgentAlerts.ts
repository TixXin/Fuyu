import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { AgentSessionSummary } from "./api";
import { sessionKey } from "./unseen";
import { useAgentApprovals } from "./approvals/useAgentApprovals";
import { useAgentApprovalSettings } from "./approvals/useAgentApprovalSettings";
import { alertKindsOf, useAgentAlerts } from "./useAgentAlerts";
import { useAgentTestNotice } from "./useAgentTestNotice";
import { useAgentSounds } from "./sounds/useAgentSounds";
import { useAgentPush } from "./push/useAgentPush";
import { reminderSound } from "./sounds/events";
import { playAgentSound } from "./sounds/player";
import { useAgentSoundSettings } from "./sounds/useAgentSoundSettings";
import { useNoticePause } from "../../lib/notice-pause/useNoticePause";
import type { IslandSettings } from "../../lib/settings/types";
import type { IslandHost } from "../plugin-kernel/islandHost";
import { useIslandHovered } from "../plugin-kernel/useHoverHold";
import { useOutsideClick } from "../plugin-kernel/useOutsideClick";

type IslandAgentAlertsOptions = {
  sessions: AgentSessionSummary[];
  unseen: ReadonlySet<string>;
  settings: IslandSettings;
  enabled: boolean;
  mode: string;
  page: string;
  openIslandPage: (page: "agents") => void;
  collapseIsland: () => void;
  host: IslandHost;
};

export function useIslandAgentAlerts({ sessions, unseen, settings, enabled, mode, page, openIslandPage, collapseIsland, host }: IslandAgentAlertsOptions) {
  const isOpenOnAgents = mode === "expanded" && page === "agents";
  const autoOpenedRef = useRef(false);
  const onOpen = () => {
    autoOpenedRef.current = true;
    openIslandPage("agents");
  };
  const [approvalSettings] = useAgentApprovalSettings();
  const approvals = useAgentApprovals({
    enabled: enabled && approvalSettings.onIsland,
    whenInFront: approvalSettings.whenInFront,
    autoExpandApproval: settings.agentAlertApproval,
    autoExpandQuestion: settings.agentAlertQuestion,
    sessions,
    isOpenOnAgents,
    onOpen,
    onClose: collapseIsland,
  });
  const waiting = approvals.current !== null;
  const waitingRef = useRef(waiting);
  useLayoutEffect(() => {
    waitingRef.current = waiting;
  }, [waiting]);

  useEffect(() => {
    const takeOver = (event: PointerEvent) => {
      if (!(event.target instanceof Element && event.target.closest(".agent-approval"))) autoOpenedRef.current = false;
    };
    window.addEventListener("pointerdown", takeOver, true);
    return () => window.removeEventListener("pointerdown", takeOver, true);
  }, []);

  const wasOpenOnAgentsRef = useRef(isOpenOnAgents);
  useEffect(() => {
    if (wasOpenOnAgentsRef.current && !isOpenOnAgents) autoOpenedRef.current = false;
    wasOpenOnAgentsRef.current = isOpenOnAgents;
  }, [isOpenOnAgents]);

  const wasWaitingRef = useRef(waiting);
  useEffect(() => {
    const ended = wasWaitingRef.current && !waiting;
    wasWaitingRef.current = waiting;
    if (ended && autoOpenedRef.current && isOpenOnAgents) {
      autoOpenedRef.current = false;
      collapseIsland();
    }
  }, [waiting, isOpenOnAgents, collapseIsland]);

  useAgentSounds(sessions, enabled, unseen);
  const { paused } = useNoticePause();
  useAgentPush(sessions, settings.agentStatusEnabled && !paused, unseen);
  const isHovered = useIslandHovered(host);
  const [soundSettings] = useAgentSoundSettings();
  const remind = (reminded: AgentSessionSummary[]) => {
    const event = reminderSound(reminded[reminded.length - 1]);
    if (soundSettings.enabled && soundSettings.events[event]) playAgentSound(event, soundSettings);
  };
  const { alerted: rawAlerted, stack: alertedStack, recent: recentNotices, recallRecent, dismissRecent, clearRecent, pin, showTest, dismissTest } = useAgentAlerts({
    sessions,
    kinds: alertKindsOf(settings),
    dwell: {
      completedMs: settings.agentAlertSeconds * 1000,
      yourTurnMs: settings.agentNoticeYourTurnSeconds * 1000,
      failedMs: settings.agentNoticeFailedSeconds * 1000,
      hoverHold: settings.agentNoticeHoverHold,
      afterHoverMs: settings.agentNoticeAfterHoverSeconds * 1000,
      hoverMaxMs: settings.agentNoticeHoverMaxSeconds * 1000,
    },
    recentLimit: settings.agentNoticeRecentBar ? settings.agentNoticeRecentLimit : 0,
    canAlert: enabled,
    isOpenOnAgents,
    isCollapsed: mode === "collapsed",
    onOpen,
    onClose: () => {
      if (!waitingRef.current) collapseIsland();
    },
    remindAfterMs: settings.agentRemindSeconds * 1000,
    onRemind: remind,
    looked: (session) => !unseen.has(sessionKey(session)),
    isHovered,
  });
  const [expandedReading, setExpandedReading] = useState(false);
  const alertedKey = rawAlerted?.key ?? null;
  useEffect(() => {
    if (alertedKey === null) setExpandedReading(false);
  }, [alertedKey]);
  const toggleExpandedReading = useCallback(() => {
    setExpandedReading((current) => {
      const next = !current;
      if (next) pin();
      return next;
    });
  }, [pin]);
  const alertedSession = useMemo(
    () => (rawAlerted ? { ...rawAlerted, expanded: expandedReading, onToggleExpand: toggleExpandedReading } : null),
    [rawAlerted, expandedReading, toggleExpandedReading],
  );
  const shownApprovals = useAgentTestNotice({ cards: approvalSettings.onIsland, approvals, alerted: alertedSession, showTest, dismissTest, sounds: soundSettings });
  const mustHandle = alertedSession?.session.phase === "waiting";
  useOutsideClick(alertedSession !== null && !mustHandle && !waiting && isOpenOnAgents, collapseIsland, host);
  const agentCardHeight = shownApprovals.current ? shownApprovals.cardHeight : alertedSession?.rowHeight;
  const alertPopup = isOpenOnAgents && (shownApprovals.current !== null || alertedSession !== null);
  const alertWide = shownApprovals.current !== null || expandedReading;
  const alertWidth = !alertWide && alertedSession !== null ? settings.agentNoticeWidth : undefined;
  const alertResizable = alertedSession !== null && shownApprovals.current === null && settings.agentNoticeResizable;
  return {
    alertedSession,
    alertedStack,
    recentNotices,
    recallRecent,
    dismissRecent,
    clearRecent,
    approvals: shownApprovals,
    agentCardHeight,
    alertPopup,
    alertWide,
    alertWidth,
    alertResizable,
    expandedReading,
  };
}
