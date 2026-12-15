import { useEffect, useState } from "react";
import { Check, CheckCheck, ShieldOff, SquareTerminal, X } from "lucide-react";
import { handBackLabel } from "./handBackLabel";
import { useTranslation } from "../../../i18n";
import { focusAgentWindow, type AgentSessionSummary } from "../api";
import { sessionProject } from "../sessionList";
import { AGENT_PROVIDER_LABELS } from "../status";
import { AgentNoticeCard } from "../notice/AgentNoticeCard";
import { NoticeActions, type NoticeAction } from "../notice/NoticeActions";
import { approvalCommandLines, DEFAULT_AGENT_NOTICE_OPTIONS, type AgentNoticeOptions } from "../notice/noticeOptions";
import { APPROVAL_HOTKEYS, type AgentApprovalDecision } from "./api";
import type { AgentApprovals } from "./useAgentApprovals";
import { useApprovalCard } from "./useApprovalCard";
import { alwaysAllowRules, approvalPreview } from "./preview";
import { ApprovalPreview } from "./ApprovalPreview";
import "./AgentApprovalCard.css";

export { APPROVAL_ARM_MS } from "./useApprovalCard";

export function AgentApprovalCard({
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
  const [expanded, setExpanded] = useState(false);
  const id = request?.id;
  const { armed, cardRef, actRef } = useApprovalCard(approvals, APPROVAL_HOTKEYS, !inPreview && !receipt);

  useEffect(() => {
    setExpanded(false);
  }, [id]);

  if (!request) return null;
  const labels = t.agent.approval;
  const copy = t.agentNotice;
  const session = approvals.sample ?? sessions.find((item) => item.provider === request.agent && item.sessionId === request.sessionId);
  const cwd = session?.cwd ?? request.cwd;
  const project = sessionProject(cwd);
  const title = session?.title ?? project ?? AGENT_PROVIDER_LABELS[request.agent];
  const via = request.submittedBy ? labels.submittedBy(request.submittedBy.displayName) : null;
  const prefix = [via, request.remoteHost, project && project !== title ? project : null].filter(Boolean).join(" · ") || null;
  const preview = approvalPreview(request.toolInput);
  const rules = request.agent === "claudeCode" ? alwaysAllowRules(request.permissionSuggestions) : [];

  const cursorDual = request.agent === "cursor";
  const focusAgent = () => {
    if (inPreview || approvals.sample) return;
    void focusAgentWindow(request.agent, cwd, session?.title ?? null, request.remoteHost ? "" : request.sessionId).catch((error: unknown) =>
      console.error("Failed to focus the agent window", error),
    );
  };
  const toTerminal = () => {
    approvals.decide("terminal");
    focusAgent();
  };
  const decideAndFocus = (action: AgentApprovalDecision) => {
    approvals.decide(action);
    if (cursorDual) focusAgent();
  };
  actRef.current = (action) => {
    if (action === "terminal") toTerminal();
    else if (action !== "allowAlways" || rules.length > 0) decideAndFocus(action);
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
    : cursorDual
    ? [{ id: "terminal", label: labels.toCursor, icon: SquareTerminal, disabled: !armed, primary: true, shortcut: keyOf("terminal"), hint: labels.toCursorHint, onClick: toTerminal }]
    : [
      { id: "deny", label: labels.deny, icon: X, disabled: !armed, shortcut: keyOf("deny"), onClick: () => approvals.decide("deny") },
      { id: "terminal", ...handBackLabel(session?.host, labels), disabled: !armed, shortcut: keyOf("terminal"), onClick: toTerminal },
      ...(rules.length > 0 ? [{ id: "always", label: labels.allowAlways(rules.length), icon: CheckCheck, disabled: !armed, hint: labels.allowAlwaysHint(rules), onClick: () => approvals.decide("allowAlways") }] : []),
      { id: "allow", label: labels.allow, icon: Check, disabled: !armed, primary: true, shortcut: keyOf("allow"), onClick: () => approvals.decide("allow") },
    ];

  return (
    <AgentNoticeCard
      key={receipt ? `receipt-${request.id}` : request.id}
      className="agent-approval"
      noticeStyle={options.style}
      tone={receipt ? (receiptAllowed ? "done" : "failed") : "needs"}
      provider={request.agent}
      headline={statusInBand ? request.toolName : copy.headline.needs(request.toolName)}
      state={receiptLabel ?? copy.state.needs}
      title={title}
      titlePrefix={prefix}
      scrollbar={options.scrollbar}
      count={approvals.queued > 0 ? labels.more(approvals.queued) : null}
      role="alertdialog"
      ariaLabel={receiptLabel ? `${title} · ${receiptLabel}` : `${title} · ${labels.label(request.toolName)}`}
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
          {preview.note && <p className="agent-approval__note">{preview.note}</p>}
          <ApprovalPreview
            toolInput={request.toolInput}
            expanded={expanded}
            onToggle={() => setExpanded((value) => !value)}
            lines={approvalCommandLines(options.commandLines)}
          />
        </>
      }
      actions={<NoticeActions actions={actions} order={options.buttonOrder} showKeys={options.showKeys} />}
    />
  );
}
