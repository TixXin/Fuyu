import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { detectAlerts, phasesOf, takeDueReminders, trackWaiting, waitingAllowed, type AgentAlert, type AgentAlertKinds, type SessionPhases, type WaitingReminders } from "./alerts";
import { agentSessionsInFront, type AgentSessionSummary } from "./api";
import { clearlyInFront, frontQuery } from "./frontSessions";
import { addNotices, hoverNotices, pruneNotices, refreshHoverActivity, sameNotices, sortNotices, type AlertedNotice, type NoticeDwell, type NoticeEntry } from "./noticeDwell";
import { recordRecentNotices, removeRecentNotice, syncRecentNotices, trimRecentNotices, type RecentNotice } from "./recentNotices";
import { isTestSession, testNoticeBlock, testNotices, type TestNoticeOutcome } from "./testNotice";

export { alertKindsOf } from "./alerts";
export type { AlertedNotice, NoticeDwell } from "./noticeDwell";
export type { RecentNotice } from "./recentNotices";

const NOTICE_TICK_MS = 200;
const REMIND_CHECK_MS = 5000;
const ACTIVITY_REFRESH_MS = 1000;

export type AlertedSession = AlertedNotice & {
  rowHeight: number;
  measure: (rowHeight: number) => void;
  openAgentPage?: () => void;
  dismiss?: (key: string) => void;
  pin?: () => void;
  expanded?: boolean;
  onToggleExpand?: () => void;
};

export type AgentAlerts = {
  alerted: AlertedSession | null;
  stack: readonly AlertedNotice[];
  recent: readonly RecentNotice[];
  recallRecent: (entry: RecentNotice) => void;
  dismissRecent: (key: string) => void;
  clearRecent: () => void;
  pin: () => void;
  showTest: (alerts: readonly AgentAlert[]) => TestNoticeOutcome;
  dismissTest: () => void;
};

const DEFAULT_ROW_HEIGHT = 78;
const NO_NOTICES: NoticeEntry[] = [];
const NO_RECENT: RecentNotice[] = [];
const notHovered = () => false;
const notLooked = () => false;
const isRealNotice = (entry: NoticeEntry) => !isTestSession(entry.session);

type AgentAlertOptions = {
  sessions: AgentSessionSummary[];
  kinds: AgentAlertKinds;
  dwell: NoticeDwell;
  recentLimit?: number;
  canAlert: boolean;
  isOpenOnAgents: boolean;
  isCollapsed: boolean;
  onOpen: () => void;
  onClose: () => void;
  remindAfterMs?: number;
  onRemind?: (sessions: AgentSessionSummary[]) => void;
  looked?: (session: AgentSessionSummary) => boolean;
  isHovered?: () => boolean;
};

export function useAgentAlerts({ sessions, kinds, dwell, recentLimit = 0, canAlert, isOpenOnAgents, isCollapsed, onOpen, onClose, remindAfterMs = 0, onRemind, looked = notLooked, isHovered = notHovered }: AgentAlertOptions): AgentAlerts {
  const [notices, setNotices] = useState<NoticeEntry[]>(NO_NOTICES);
  const [recent, setRecent] = useState<RecentNotice[]>(NO_RECENT);
  const [rowHeight, setRowHeight] = useState(DEFAULT_ROW_HEIGHT);
  const noticesRef = useRef<NoticeEntry[]>(NO_NOTICES);
  const phasesRef = useRef<SessionPhases | null>(null);
  const openedByAlertRef = useRef(false);
  const [ticking, setTicking] = useState(false);
  const sessionsRef = useRef(sessions);
  const latest = useRef({ dwell, recentLimit, canAlert, isOpenOnAgents, isCollapsed, onOpen, onClose, onRemind, looked, isHovered });
  useLayoutEffect(() => {
    latest.current = { dwell, recentLimit, canAlert, isOpenOnAgents, isCollapsed, onOpen, onClose, onRemind, looked, isHovered };
    sessionsRef.current = sessions;
  });

  const rememberRemoved = useCallback((previous: readonly NoticeEntry[], next: readonly NoticeEntry[], now: number) => {
    const limit = latest.current.recentLimit;
    if (limit <= 0 || previous.length === 0) return;
    const kept = new Set(next.map((entry) => entry.key));
    const removed = previous.filter((entry) => !kept.has(entry.key) && isRealNotice(entry) && !entry.recalled);
    if (removed.length > 0) {
      setRecent((current) => recordRecentNotices(current, removed, limit, now));
    }
  }, []);

  const commit = useCallback((next: NoticeEntry[], record = false, now = Date.now()) => {
    const previous = noticesRef.current;
    if (sameNotices(next, previous)) return;
    if (record) rememberRemoved(previous, next, now);
    noticesRef.current = next;
    setNotices(next);
  }, [rememberRemoved]);

  useEffect(() => {
    setRecent((current) => trimRecentNotices(current, recentLimit));
  }, [recentLimit]);

  useEffect(() => {
    setRecent((current) => syncRecentNotices(current, sessions));
  }, [sessions]);

  const stopAuto = useCallback(() => {
    openedByAlertRef.current = false;
    setTicking(false);
  }, []);

  useEffect(() => {
    const keepOpen = (event: PointerEvent) => {
      stopAuto();
      const target = event.target instanceof Element ? event.target : null;
      if (target?.closest(".agent-sessions__list, .island-resize")) return;
      commit(target?.closest(".agent-approval") ? noticesRef.current.filter((entry) => !isRealNotice(entry)) : NO_NOTICES, true);
    };
    window.addEventListener("pointerdown", keepOpen, true);
    return () => window.removeEventListener("pointerdown", keepOpen, true);
  }, [commit, stopAuto]);

  const leftAgentPage = !isCollapsed && !isOpenOnAgents;
  const wasExpandedRef = useRef(!isCollapsed);
  useEffect(() => {
    const collapsedNow = isCollapsed && wasExpandedRef.current;
    wasExpandedRef.current = !isCollapsed;
    if (isCollapsed) stopAuto();
    if (collapsedNow || leftAgentPage) commit(NO_NOTICES, true);
  }, [isCollapsed, leftAgentPage, commit, stopAuto]);

  const refresh = useCallback((entries: NoticeEntry[], now: number) => {
    const current = latest.current;
    const next = pruneNotices(entries, sessionsRef.current, (session) => !current.looked(session), now, current.dwell.hoverMaxMs);
    commit(next, true, now);
    if (next.length > 0) return;
    stopAuto();
    if (current.isOpenOnAgents) current.onClose();
  }, [commit, stopAuto]);

  useEffect(() => {
    if (!ticking) return;
    let hovered = false;
    let lastActivity = 0;
    const bump = () => {
      const now = Date.now();
      if (now - lastActivity < ACTIVITY_REFRESH_MS || !latest.current.isHovered()) return;
      lastActivity = now;
      commit(refreshHoverActivity(noticesRef.current, now, latest.current.dwell));
    };
    const onSelection = () => {
      const selection = window.getSelection();
      if (selection && !selection.isCollapsed && selection.toString().length > 0) bump();
    };
    const tick = () => {
      const now = Date.now();
      const hoveredNow = latest.current.isHovered();
      const needsPause = hoveredNow && latest.current.dwell.hoverHold && noticesRef.current.some((entry) => entry.pausedAt === null);
      if (hoveredNow === hovered && !needsPause) return refresh(noticesRef.current, now);
      hovered = hoveredNow;
      refresh(hoverNotices(noticesRef.current, hovered, now, latest.current.dwell), now);
    };
    tick();
    const timer = window.setInterval(tick, NOTICE_TICK_MS);
    window.addEventListener("wheel", bump, { passive: true, capture: true });
    window.addEventListener("pointermove", bump, { passive: true, capture: true });
    document.addEventListener("selectionchange", onSelection);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("wheel", bump, true);
      window.removeEventListener("pointermove", bump, true);
      document.removeEventListener("selectionchange", onSelection);
    };
  }, [ticking, refresh, commit]);

  useEffect(() => {
    if (openedByAlertRef.current) refresh(noticesRef.current, Date.now());
  }, [sessions, refresh]);

  const popUpRef = useRef((alerts: AgentAlert[], onShown?: (shown: AgentAlert[]) => void) => {
    const targets = alerts.map((alert) => alert.session);
    void agentSessionsInFront(frontQuery(targets, sessionsRef.current))
      .catch((error: unknown) => {
        console.error("Failed to check which agent windows are in front", error);
        return [] as string[];
      })
      .then((front) => {
        const inFront = clearlyInFront(front, targets);
        const shown = alerts.filter((alert) => !inFront.includes(alert.session.sessionId));
        const current = latest.current;
        if (shown.length === 0 || !current.canAlert) return;
        onShown?.(shown);
        if (!(current.isCollapsed || openedByAlertRef.current)) return;
        const base = openedByAlertRef.current ? noticesRef.current.filter(isRealNotice) : NO_NOTICES;
        commit(addNotices(base, shown, current.dwell, Date.now(), current.isHovered()));
        openedByAlertRef.current = true;
        setTicking(true);
        current.onOpen();
      });
  });

  const { started, completed, failed, waiting, approval, question } = kinds;
  useEffect(() => {
    const alerts = detectAlerts(phasesRef.current, sessions, { started, completed, failed, waiting, approval, question });
    phasesRef.current = phasesOf(sessions, phasesRef.current);
    if (alerts.length > 0 && latest.current.canAlert) popUpRef.current(alerts);
  }, [sessions, started, completed, failed, waiting, approval, question]);

  const remindersRef = useRef<WaitingReminders>({ since: new Map(), reminded: new Set() });
  useEffect(() => {
    if (remindAfterMs > 0) trackWaiting(remindersRef.current, sessions, Date.now());
  }, [sessions, remindAfterMs]);
  useEffect(() => {
    if (remindAfterMs <= 0 || !waiting) return;
    const check = () => {
      const due = takeDueReminders(remindersRef.current, sessionsRef.current, Date.now(), remindAfterMs, latest.current.looked)
        .filter((session) => waitingAllowed(session, { waiting, approval, question }));
      if (due.length > 0 && latest.current.canAlert) {
        popUpRef.current(due.map((session) => ({ kind: "waiting", session })), (shown) => latest.current.onRemind?.(shown.map((alert) => alert.session)));
      }
    };
    check();
    return visibilityInterval(check, Math.min(REMIND_CHECK_MS, Math.max(50, remindAfterMs / 4)));
  }, [remindAfterMs, waiting, approval, question]);

  const openAgentPage = useCallback(() => {
    stopAuto();
    commit(NO_NOTICES, true);
  }, [commit, stopAuto]);

  const dismiss = useCallback((key: string) => {
    refresh(noticesRef.current.filter((entry) => entry.key !== key), Date.now());
  }, [refresh]);

  const recallRecent = useCallback((entry: RecentNotice) => {
    stopAuto();
    setRecent((current) => removeRecentNotice(current, entry.key));
    const pinned: NoticeEntry = {
      key: entry.key,
      kind: entry.kind,
      session: entry.session,
      arrived: Date.now(),
      stay: "looked",
      deadline: Infinity,
      pausedAt: null,
      hovered: false,
      wasUnseen: false,
      recalled: true,
    };
    commit([pinned]);
    latest.current.onOpen();
  }, [commit, stopAuto]);

  const dismissRecent = useCallback((key: string) => {
    setRecent((current) => removeRecentNotice(current, key));
  }, []);

  const clearRecent = useCallback(() => {
    setRecent(NO_RECENT);
  }, []);

  const showTest = useCallback((alerts: readonly AgentAlert[]): TestNoticeOutcome => {
    const current = latest.current;
    const blocked = testNoticeBlock(noticesRef.current, current.canAlert, current.isCollapsed);
    if (blocked) return blocked;
    commit(testNotices(alerts, current.dwell, Date.now()));
    openedByAlertRef.current = true;
    setTicking(true);
    current.onOpen();
    return "shown";
  }, [commit]);
  const dismissTest = useCallback(() => {
    if (noticesRef.current.some((entry) => !isRealNotice(entry))) refresh(noticesRef.current.filter(isRealNotice), Date.now());
  }, [refresh]);

  return useMemo(() => {
    const stack = sortNotices(notices).map(({ key, kind, session }): AlertedNotice => ({ key, kind, session }));
    const top = stack[0];
    return {
      alerted: top ? { ...top, rowHeight, measure: setRowHeight, openAgentPage, dismiss, pin: stopAuto } : null,
      stack,
      recent,
      recallRecent,
      dismissRecent,
      clearRecent,
      pin: stopAuto,
      showTest,
      dismissTest,
    };
  }, [notices, recent, rowHeight, openAgentPage, dismiss, stopAuto, recallRecent, dismissRecent, clearRecent, showTest, dismissTest]);
}
