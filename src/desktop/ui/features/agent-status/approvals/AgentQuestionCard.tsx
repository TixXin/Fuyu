import { useEffect, useMemo, useState } from "react";
import { Check, Send, ShieldOff } from "lucide-react";
import { handBackLabel } from "./handBackLabel";
import { useTranslation } from "../../../i18n";
import { focusAgentWindow, type AgentSessionSummary } from "../api";
import { sessionProject } from "../sessionList";
import { AGENT_PROVIDER_LABELS } from "../status";
import { APPROVAL_HOTKEYS } from "./api";
import type { AgentApprovals } from "./useAgentApprovals";
import { AgentNoticeCard } from "../notice/AgentNoticeCard";
import { NoticeActions, type NoticeAction } from "../notice/NoticeActions";
import { DEFAULT_AGENT_NOTICE_OPTIONS, type AgentNoticeOptions } from "../notice/noticeOptions";
import { useApprovalCard } from "./useApprovalCard";
import { answerOf, answersFor, answersOnPick, EMPTY_PICK, optionIndexOfKey, optionKey, parseQuestions, togglePick, type QuestionPick } from "./questions";
import "./AgentQuestionCard.css";

const QUESTION_HOTKEYS = APPROVAL_HOTKEYS.filter((hotkey) => hotkey.action === "terminal");

export function AgentQuestionCard({
  approvals,
  sessions,
  options = DEFAULT_AGENT_NOTICE_OPTIONS,
  preview = false,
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
  const questions = useMemo(() => parseQuestions(request?.toolInput), [request?.toolInput]);
  const [picks, setPicks] = useState<QuestionPick[]>([]);
  const { armed, cardRef, actRef } = useApprovalCard(approvals, QUESTION_HOTKEYS, !preview && !receipt);

  useEffect(() => {
    setPicks([]);
  }, [id]);

  const session = request && (approvals.sample ?? sessions.find((item) => item.provider === request.agent && item.sessionId === request.sessionId));
  const cwd = session?.cwd ?? request?.cwd ?? null;
  const answers = answersFor(questions, picks);
  const instant = answersOnPick(questions);

  const toTerminal = () => {
    if (!request) return;
    approvals.decide("terminal");
    if (preview || approvals.sample) return;
    void focusAgentWindow(request.agent, cwd, session?.title ?? null, request.remoteHost ? "" : request.sessionId).catch((error: unknown) =>
      console.error("Failed to focus the agent window", error),
    );
  };
  actRef.current = (action) => {
    if (action === "terminal") toTerminal();
  };

  const update = (index: number, change: (pick: QuestionPick) => QuestionPick) =>
    setPicks((current) => questions.map((_, at) => (at === index ? change(current[at] ?? EMPTY_PICK) : current[at] ?? EMPTY_PICK)));
  const pick = (index: number, label: string) => {
    if (!armed) return;
    if (instant) {
      approvals.decide("answer", { [questions[0].question]: label });
      return;
    }
    update(index, (current) => togglePick(current, questions[index], label));
  };
  const submit = () => {
    if (armed && answers) approvals.decide("answer", answers);
  };

  const activeIndex = Math.max(0, questions.findIndex((_, index) => !answerOf(picks[index])));
  useEffect(() => {
    if (!armed || preview || receipt) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.altKey || event.metaKey) return;
      if (event.target instanceof HTMLElement && event.target.matches("input, textarea")) return;
      const option = questions[activeIndex]?.options[optionIndexOfKey(event.key)];
      if (!option) return;
      event.preventDefault();
      pick(activeIndex, option.label);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  if (!request) return null;
  const labels = t.agent.question;
  const approvalLabels = t.agent.approval;
  const project = sessionProject(cwd);
  const title = session?.title ?? project ?? AGENT_PROVIDER_LABELS[request.agent];
  const prefix = [request.remoteHost, project && project !== title ? project : null].filter(Boolean).join(" · ") || null;
  const terminalKey = options.showKeys ? QUESTION_HOTKEYS[0]?.shortcut : undefined;
  const receiptAllowed = receipt ? receipt.decision !== "deny" : false;
  const receiptLabel = receipt
    ? receipt.decision === "answer"
      ? approvalLabels.pluginReceipt.answered(receipt.decidedBy.displayName)
      : receipt.decision === "allowSession"
        ? approvalLabels.pluginReceipt.allowedSession(receipt.decidedBy.displayName)
        : receipt.decision === "allow"
          ? approvalLabels.pluginReceipt.allowed(receipt.decidedBy.displayName)
          : approvalLabels.pluginReceipt.denied(receipt.decidedBy.displayName)
    : null;
  const actions: NoticeAction[] = receipt
    ? [
      { id: "revoke", label: approvalLabels.pluginReceipt.revoke, icon: ShieldOff, onClick: () => approvals.revokePluginGrant?.(receipt.decidedBy.pluginId) },
      { id: "dismiss", label: approvalLabels.pluginReceipt.dismiss, icon: Check, primary: true, onClick: () => approvals.dismissReceipt?.() },
    ]
    : [
      { id: "terminal", ...handBackLabel(session?.host, approvalLabels), disabled: !armed, shortcut: terminalKey, onClick: toTerminal },
      ...(!instant || picks.some((item) => item?.text.trim())
        ? [{ id: "submit", label: labels.submit, icon: Send, disabled: !armed || !answers, primary: true, onClick: submit }]
        : []),
    ];

  return (
    <AgentNoticeCard
      key={receipt ? `receipt-${request.id}` : request.id}
      className="agent-approval agent-question"
      noticeStyle={options.style}
      tone={receipt ? (receiptAllowed ? "done" : "failed") : "yourTurn"}
      provider={request.agent}
      headline={statusInBand ? "" : t.agentNotice.headline.question}
      state={receiptLabel ?? t.agentNotice.state.question}
      title={title}
      titlePrefix={prefix}
      scrollbar={options.scrollbar}
      count={approvals.queued > 0 ? approvalLabels.more(approvals.queued) : null}
      role="alertdialog"
      ariaLabel={receiptLabel ? `${title} · ${receiptLabel}` : `${title} · ${labels.label}`}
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
      body={questions.map((question, index) => {
        const current = picks[index] ?? EMPTY_PICK;
        return (
          <fieldset key={question.question} className="agent-question__item">
            <legend className="agent-question__text">
              {question.header && <span className="agent-question__header">{question.header}</span>}
              {question.question}
            </legend>
            <div className={`agent-question__options${question.options.some((option) => option.description) ? " agent-question__options--detailed" : ""}`} role={question.multiSelect ? "group" : "radiogroup"}>
              {question.options.map((option, at) => {
                const chosen = current.labels.includes(option.label);
                return (
                  <button
                    key={option.label}
                    className={`agent-question__option${chosen ? " agent-question__option--chosen" : ""}`}
                    type="button"
                    role={question.multiSelect ? "checkbox" : "radio"}
                    aria-checked={chosen}
                    disabled={!armed || Boolean(receipt)}
                    onClick={() => pick(index, option.label)}
                  >
                    {!receipt && index === activeIndex && optionKey(at) && <span className="agent-question__key" aria-hidden="true">{optionKey(at)}</span>}
                    <span className="agent-question__option-text">
                      <span className="agent-question__option-label">{option.label}</span>
                      {option.description && <span className="agent-question__option-desc">{option.description}</span>}
                    </span>
                  </button>
                );
              })}
            </div>
            {!receipt && (
              <input
                className="agent-question__other"
                type="text"
                value={current.text}
                placeholder={labels.other}
                aria-label={`${question.question} · ${labels.other}`}
                onChange={(event) => update(index, (pick) => ({ ...pick, text: event.target.value }))}
                onKeyDown={(event) => {
                  if (event.key === "Enter") submit();
                }}
              />
            )}
          </fieldset>
        );
      })}
      actions={<NoticeActions actions={actions} order={options.buttonOrder} showKeys={options.showKeys} />}
    />
  );
}
