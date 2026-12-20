import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { agentSessionsInFront, type AgentSessionSummary } from "../api";
import {
  decideAgentApproval,
  getPendingAgentApprovals,
  setAgentApprovalEnabled,
  setPluginApprovalGrant,
  listenAgentApprovalClosed,
  listenAgentApprovalRequested,
  type AgentApprovalDecidedBy,
  type AgentApprovalDecision,
  type AgentQuestionAnswers,
  type AgentApprovalRequest,
} from "./api";
import { clearlyInFront, frontQuery } from "../frontSessions";
import { closeAgentAsk, answerAgentAsk, getAgentAsks, listenAgentAsks } from "../asks/api";
import { askProvider, replyOf, type AgentAsk } from "../asks/askModel";
import { pickActiveApprovalRequest, shouldAutoExpandRequest } from "./autoExpand";

const DEFAULT_CARD_HEIGHT = 148;
export const PLUGIN_RECEIPT_MS = 4000;

export type PluginApprovalReceipt = {
  request: AgentApprovalRequest;
  decision: "allow" | "allowSession" | "deny" | "answer";
  decidedBy: AgentApprovalDecidedBy;
};

export type AgentApprovals = {
  current: AgentApprovalRequest | null;
  receipt?: PluginApprovalReceipt | null;
  dismissReceipt?: () => void;
  revokePluginGrant?: (pluginId: string) => void;
  queued: number;
  decide: (decision: AgentApprovalDecision, answers?: AgentQuestionAnswers, message?: string) => void;
  cardHeight: number;
  measure: (height: number) => void;
  sample?: AgentSessionSummary;
};

type AgentApprovalOptions = {
  enabled: boolean;
  whenInFront?: boolean;
  autoExpandApproval?: boolean;
  autoExpandQuestion?: boolean;
  sessions?: AgentSessionSummary[];
  isOpenOnAgents: boolean;
  onOpen: () => void;
  onClose: () => void;
};

const TYPING_RETRY_MS = 1000;
const NO_SESSIONS: AgentSessionSummary[] = [];
export const HAND_BACK_GRACE_MS = 3000;

function isTyping() {
  const element = document.activeElement;
  return element instanceof HTMLElement && (element.isContentEditable || element.matches("input, textarea"));
}

function report(error: unknown) {
  console.error("Failed to answer an agent permission request", error);
}

function askRequest(ask: AgentAsk): AgentApprovalRequest {
  return {
    id: -ask.id,
    kind: "question",
    agent: askProvider(ask.source) ?? "claudeCode",
    sessionId: "",
    cwd: ask.cwd,
    toolName: "ask_user",
    toolInput: null,
    permissionSuggestions: null,
    receivedAt: ask.askedAt,
    ask,
  };
}

function settleAsk(ask: AgentAsk, decision: AgentApprovalDecision, answers?: AgentQuestionAnswers) {
  const done = decision === "answer" ? answerAgentAsk(ask.id, replyOf(answers)) : closeAgentAsk(ask.id, decision === "deny");
  void done.catch(report);
}

export function useAgentApprovals({ enabled, whenInFront = false, autoExpandApproval = true, autoExpandQuestion = true, sessions = NO_SESSIONS, isOpenOnAgents, onOpen, onClose }: AgentApprovalOptions): AgentApprovals {
  const [queue, setQueue] = useState<AgentApprovalRequest[]>([]);
  const [asks, setAsks] = useState<AgentAsk[]>([]);
  const [receipt, setReceipt] = useState<PluginApprovalReceipt | null>(null);
  const [cardHeight, setCardHeight] = useState(DEFAULT_CARD_HEIGHT);
  const openedRef = useRef(false);
  const queueRef = useRef<AgentApprovalRequest[]>([]);
  const receiptTimerRef = useRef<number | undefined>(undefined);
  const latest = useRef({ enabled, whenInFront, sessions, isOpenOnAgents, onOpen, onClose });
  useLayoutEffect(() => {
    latest.current = { enabled, whenInFront, sessions, isOpenOnAgents, onOpen, onClose };
    queueRef.current = queue;
  });

  const dismissReceipt = useCallback(() => {
    if (receiptTimerRef.current !== undefined) {
      window.clearTimeout(receiptTimerRef.current);
      receiptTimerRef.current = undefined;
    }
    setReceipt(null);
  }, []);

  const showReceipt = useCallback((next: PluginApprovalReceipt) => {
    if (receiptTimerRef.current !== undefined) window.clearTimeout(receiptTimerRef.current);
    setReceipt(next);
    receiptTimerRef.current = window.setTimeout(() => {
      receiptTimerRef.current = undefined;
      setReceipt(null);
    }, PLUGIN_RECEIPT_MS);
  }, []);

  const drop = useCallback((id: number) => setQueue((items) => items.filter((item) => item.id !== id)), []);

  useEffect(() => {
    const handBack = (request: AgentApprovalRequest) => {
      void decideAgentApproval(request.id, "terminal").catch(report);
    };
    const admit = (request: AgentApprovalRequest) => {
      if (!latest.current.enabled) return handBack(request);
      const queue = () => setQueue((items) => (items.some((item) => item.id === request.id) ? items : [...items, request]));
      if (latest.current.whenInFront) return queue();
      const target = { provider: request.agent, sessionId: request.sessionId };
      void agentSessionsInFront(frontQuery([target], latest.current.sessions))
        .catch(() => [] as string[])
        .then((front) => {
          const inFront = clearlyInFront(front, [target]);
          if (inFront.includes(request.sessionId) || !latest.current.enabled) handBack(request);
          else queue();
        });
    };

    let cancelled = false;
    const stops: (() => void)[] = [];
    const keep = (stop: () => void) => (cancelled ? stop() : stops.push(stop));
    void listenAgentApprovalRequested(admit).then(keep).catch(report);
    void listenAgentApprovalClosed((closed) => {
      const existing = queueRef.current.find((item) => item.id === closed.id);
      drop(closed.id);
      if (
        closed.decidedBy?.kind === "plugin"
        && (closed.decision === "allow" || closed.decision === "allowSession" || closed.decision === "deny" || closed.decision === "answer")
      ) {
        const target = existing ?? closed.request;
        if (target) showReceipt({ request: target, decision: closed.decision, decidedBy: closed.decidedBy });
      }
    })
      .then(keep)
      .catch(report);
    void getPendingAgentApprovals()
      .then((pending) => {
        if (!cancelled) pending.forEach(admit);
      })
      .catch(report);
    return () => {
      cancelled = true;
      stops.forEach((stop) => stop());
    };
  }, [drop, showReceipt]);

  useEffect(() => () => {
    if (receiptTimerRef.current !== undefined) window.clearTimeout(receiptTimerRef.current);
  }, []);

  useEffect(() => {
    let cancelled = false;
    let stop: (() => void) | undefined;
    void listenAgentAsks(setAsks)
      .then((unlisten) => (cancelled ? unlisten() : (stop = unlisten)))
      .catch(report);
    void getAgentAsks()
      .then((pending) => {
        if (!cancelled) setAsks(pending);
      })
      .catch(report);
    return () => {
      cancelled = true;
      stop?.();
    };
  }, []);

  useEffect(() => {
    void setAgentApprovalEnabled(enabled).catch(report);
  }, [enabled]);

  useEffect(() => {
    if (enabled || queue.length === 0) return;
    const timer = window.setTimeout(() => {
      queue.forEach((request) => void decideAgentApproval(request.id, "terminal").catch(report));
      setQueue([]);
    }, HAND_BACK_GRACE_MS);
    return () => window.clearTimeout(timer);
  }, [enabled, queue]);

  const pending = useMemo(() => [...queue, ...asks.map(askRequest)], [queue, asks]);
  const expandPolicy = useMemo(() => ({ approval: autoExpandApproval, question: autoExpandQuestion }), [autoExpandApproval, autoExpandQuestion]);
  const current = receipt?.request ?? pickActiveApprovalRequest(pending, expandPolicy, isOpenOnAgents);
  const activeKey = receipt ? `receipt:${receipt.request.id}` : current ? `pending:${current.id}` : null;
  const allowExpand = receipt !== null || shouldAutoExpandRequest(current, expandPolicy);
  useEffect(() => {
    if (activeKey === null) {
      if (openedRef.current && latest.current.isOpenOnAgents) latest.current.onClose();
      openedRef.current = false;
      return;
    }
    if (!allowExpand) return;
    let timer: number | undefined;
    const open = () => {
      if (latest.current.isOpenOnAgents) return;
      if (isTyping()) {
        timer = window.setTimeout(open, TYPING_RETRY_MS);
        return;
      }
      openedRef.current = true;
      latest.current.onOpen();
    };
    open();
    return () => window.clearTimeout(timer);
  }, [activeKey, allowExpand]);

  useEffect(() => {
    if (!isOpenOnAgents) openedRef.current = false;
  }, [isOpenOnAgents]);

  const decide = useCallback(
    (decision: AgentApprovalDecision, answers?: AgentQuestionAnswers, message?: string) => {
      if (receipt || !current) return;
      const { ask } = current;
      if (ask) {
        setAsks((items) => items.filter((item) => item.id !== ask.id));
        settleAsk(ask, decision, answers);
        return;
      }
      drop(current.id);
      void decideAgentApproval(current.id, decision, message, answers).catch(report);
    },
    [receipt, current, drop],
  );

  const revokePluginGrant = useCallback(
    (pluginId: string) => {
      dismissReceipt();
      void setPluginApprovalGrant(pluginId, null).catch(report);
    },
    [dismissReceipt],
  );

  return useMemo(
    () => ({
      current,
      receipt,
      dismissReceipt,
      revokePluginGrant,
      queued: Math.max(0, pending.length - (receipt ? 0 : 1)),
      decide,
      cardHeight,
      measure: setCardHeight,
    }),
    [current, receipt, dismissReceipt, revokePluginGrant, pending.length, decide, cardHeight],
  );
}
