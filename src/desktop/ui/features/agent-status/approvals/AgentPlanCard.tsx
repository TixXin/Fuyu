import { useEffect, useState } from "react";
import { Check, CheckCheck, Send, ShieldOff, Undo2, X } from "lucide-react";
import { handBackLabel } from "./handBackLabel";
import { useTranslation } from "../../../i18n";
import { focusAgentWindow, type AgentSessionSummary } from "../api";
import { sessionProject } from "../sessionList";
import { AGENT_PROVIDER_LABELS } from "../status";
import { AgentNoticeCard } from "../notice/AgentNoticeCard";
import { NoticeActions, type NoticeAction } from "../notice/NoticeActions";
import { NoticeMessage } from "../notice/NoticeMessage";
import { DEFAULT_AGENT_NOTICE_OPTIONS, type AgentNoticeOptions } from "../notice/noticeOptions";
import { APPROVAL_HOTKEYS, type AgentApprovalDecision } from "./api";
import type { AgentApprovals } from "./useAgentApprovals";
import { useApprovalCard } from "./useApprovalCard";
import { PLAN_EXPANDED_LINES, planFeedback, planText } from "./plan";
import "./AgentPlanCard.css";

export function AgentPlanCard({
  approvals,
  sessions,
  options = DEFAULT_AGENT_NOTICE_OPTIONS,
  preview: inPreview = false,
  statusInBand = false,
}: {
  approvals: AgentApprovals;
  sessions: AgentSessionSummary[];
  options?: AgentNoticeOptions;
  preview?: boolean;
  statusInBand?: boolean;
}) {
  const t = useTranslation();
  const receipt = approvals.receipt ?? null;
  const request = receipt?.request ?? approvals.current;
  const id = request?.id;
  const [expanded, setExpanded] = useState(false);
  const [feedback, setFeedback] = useState<string | null>(null);
  const { armed, cardRef, actRef } = useApprovalCard(approvals, APPROVAL_HOTKEYS, !inPreview && !receipt);

  useEffect(() => {
    setExpanded(false);
    setFeedback(null);
  }, [id]);

  if (!request) return null;
  const labels = t.agent.approval;
  const copy = labels.plan;
  const session = approvals.sample ?? sessions.find((item) => item.provider === request.agent && item.sessionId === request.sessionId);
  const cwd = session?.cwd ?? request.cwd;
  const project = sessionProject(cwd);
  const title = session?.title ?? project ?? AGENT_PROVIDER_LABELS[request.agent];
  const prefix = [request.remoteHost, project && project !== title ? project : null].filter(Boolean).join(" · ") || null;
  const plan = planText(request.toolInput);

  const toTerminal = () => {
    approvals.decide("terminal");
    if (inPreview || approvals.sample) return;
    void focusAgentWindow(request.agent, cwd, session?.title ?? null, request.remoteHost ? "" : request.sessionId).catch((error: unknown) =>
      console.error("Failed to focus the agent window", error),
    );
  };
  const reject = (text: string) => approvals.decide("deny", undefined, planFeedback(text));
  actRef.current = (action: AgentApprovalDecision) => {
    if (action === "terminal") toTerminal();
    else if (action === "deny") {
      if (feedback === null) setFeedback("");
      else reject(feedback);
    }
    else if (action === "allow") approvals.decide("allow");
  };
  const keyOf = (action: AgentApprovalDecision) => (options.showKeys ? APPROVAL_HOTKEYS.find((hotkey) => hotkey.action === action)?.shortcut : undefined);
  const receiptAllowed = receipt ? receipt.decision !== "deny" : false;
  const receiptLabel = receipt
    ? receipt.decision === "answer"
      ? labels.pluginReceipt.answered(receipt.decidedBy.displayName)
      : receipt.decision === "allowSession"
        ? labels.pluginReceipt.allowedSession(receipt.decidedBy.displayName)
        : receipt.decision === "allow"
          ? labels.pluginReceipt.allowed(receipt.decidedBy.displayName)
          : labels.pluginReceipt.denied(receipt.decidedBy.displayName)
    : null;
  const actions: NoticeAction[] = receipt
    ? [
      { id: "revoke", label: labels.pluginReceipt.revoke, icon: ShieldOff, onClick: () => approvals.revokePluginGrant?.(receipt.decidedBy.pluginId) },
      { id: "dismiss", label: labels.pluginReceipt.dismiss, icon: Check, primary: true, onClick: () => approvals.dismissReceipt?.() },
    ]
    : feedback !== null
    ? [
      { id: "cancel", label: copy.cancel, icon: X, disabled: !armed, onClick: () => setFeedback(null) },
      { id: "send", label: copy.send, icon: Send, disabled: !armed, primary: true, shortcut: keyOf("deny"), onClick: () => reject(feedback) },
    ]
    : [
      { id: "terminal", ...handBackLabel(session?.host, labels), disabled: !armed, shortcut: keyOf("terminal"), onClick: toTerminal },
      { id: "reject", label: copy.reject, icon: Undo2, disabled: !armed, shortcut: keyOf("deny"), hint: copy.rejectHint, onClick: () => setFeedback("") },
      { id: "accept-edits", label: copy.acceptEdits, icon: CheckCheck, disabled: !armed, hint: copy.acceptEditsHint, onClick: () => approvals.decide("acceptEdits") },
      { id: "approve", label: copy.approve, icon: Check, disabled: !armed, primary: true, shortcut: keyOf("allow"), onClick: () => approvals.decide("allow") },
    ];

  return (
    <AgentNoticeCard
      key={receipt ? `receipt-${request.id}` : request.id}
      className={`agent-approval agent-plan${expanded ? " agent-plan--expanded" : ""}`}
      noticeStyle={options.style}
      tone={receipt ? (receiptAllowed ? "done" : "failed") : "needs"}
      provider={request.agent}
      headline={statusInBand ? "" : copy.headline}
      state={receiptLabel ?? t.agentNotice.state.plan}
      title={title}
      titlePrefix={prefix}
      scrollbar={options.scrollbar}
      count={approvals.queued > 0 ? labels.more(approvals.queued) : null}
      role="alertdialog"
      ariaLabel={receiptLabel ? `${title} · ${receiptLabel}` : `${title} · ${copy.label}`}
      cardRef={cardRef}
      meta={receipt && receiptLabel ? (
        <p
          className={`agent-approval__receipt agent-approval__receipt--${receiptAllowed ? "allow" : "deny"}`}
          data-plugin-receipt={receipt.decidedBy.pluginId}
          data-plugin-decision={receipt.decision}
          title={receipt.decidedBy.pluginId}
        >
          {receiptLabel}
        </p>
      ) : undefined}
      body={
        <>
          <NoticeMessage text={plan} lines={expanded ? PLAN_EXPANDED_LINES : options.messageLines} markdown={options.markdown} />
          <button className="agent-plan__toggle" type="button" aria-expanded={expanded} onClick={() => setExpanded((value) => !value)}>
            {expanded ? labels.collapse : labels.expand}
          </button>
          {feedback !== null && (
            <textarea
              className="agent-plan__feedback"
              value={feedback}
              rows={2}
              placeholder={copy.feedback}
              aria-label={copy.feedback}
              autoFocus
              onChange={(event) => setFeedback(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) reject(feedback);
                if (event.key === "Escape") setFeedback(null);
              }}
            />
          )}
        </>
      }
      actions={<NoticeActions actions={actions} order={options.buttonOrder} showKeys={options.showKeys} />}
    />
  );
}
