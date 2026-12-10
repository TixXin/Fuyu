import { useEffect, useState } from "react";
import { Check, CheckCheck, Clock, Send, X } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { sessionProject } from "../sessionList";
import type { AgentApprovals } from "../approvals/useAgentApprovals";
import { useApprovalCard } from "../approvals/useApprovalCard";
import { AgentNoticeCard } from "../notice/AgentNoticeCard";
import { NoticeActions, type NoticeAction } from "../notice/NoticeActions";
import { DEFAULT_AGENT_NOTICE_OPTIONS, type AgentNoticeOptions } from "../notice/noticeOptions";
import { askProvider, isAllowedCaller, type AgentAsk } from "./askModel";
import { useAskCallers } from "./callers";
import "../approvals/AgentQuestionCard.css";
import "./AgentAskCard.css";

const NO_HOTKEYS: { action: "terminal"; shortcut: string }[] = [];

export function AgentAskCard({
  approvals,
  ask,
  options = DEFAULT_AGENT_NOTICE_OPTIONS,
  statusInBand = false,
}: {
  approvals: AgentApprovals;
  ask: AgentAsk;
  options?: AgentNoticeOptions;
  statusInBand?: boolean;
}) {
  const t = useTranslation();
  const labels = t.agent.ask;
  const { callers, allow } = useAskCallers();
  const [allowedOnce, setAllowedOnce] = useState<number | null>(null);
  const [reply, setReply] = useState("");
  const { armed, cardRef } = useApprovalCard(approvals, NO_HOTKEYS);

  useEffect(() => {
    setReply("");
  }, [ask.id]);

  const consented = allowedOnce === ask.id || isAllowedCaller(callers, ask);
  const project = sessionProject(ask.cwd);
  const choices = ask.options.length > 0 ? ask.options : [{ id: "yes", label: labels.yes }, { id: "no", label: labels.no }];
  const written = reply.trim();
  const answer = (option: string | null) => {
    if (!armed || (option === null && !written)) return;
    approvals.decide("answer", { ...(option ? { option } : {}), ...(written ? { text: written } : {}) });
  };

  const actions: NoticeAction[] = consented
    ? [
        { id: "later", label: labels.later, icon: Clock, disabled: !armed, hint: labels.laterHint, onClick: () => approvals.decide("terminal") },
        ...(ask.allowText && written ? [{ id: "send", label: labels.send, icon: Send, disabled: !armed, primary: true, onClick: () => answer(null) }] : []),
      ]
    : [
        { id: "deny", label: labels.deny, icon: X, disabled: !armed, onClick: () => approvals.decide("deny") },
        { id: "allowOnce", label: labels.allowOnce, icon: Check, disabled: !armed, onClick: () => setAllowedOnce(ask.id) },
        { id: "allowAlways", label: labels.allowAlways, icon: CheckCheck, disabled: !armed, primary: true, onClick: () => allow(ask) },
      ];

  const body = consented ? (
    <fieldset className="agent-question__item">
      <legend className="agent-question__text">{ask.title}</legend>
      {ask.body && <p className="agent-ask__detail">{ask.body}</p>}
      <div className="agent-question__options" role="radiogroup">
        {choices.map((choice) => (
          <button key={choice.id} className="agent-question__option" type="button" role="radio" aria-checked={false} disabled={!armed} onClick={() => answer(choice.id)}>
            {choice.label}
          </button>
        ))}
      </div>
      {ask.allowText && (
        <input
          className="agent-question__other"
          type="text"
          value={reply}
          placeholder={labels.reply}
          aria-label={`${ask.title} · ${labels.reply}`}
          onChange={(event) => setReply(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") answer(null);
          }}
        />
      )}
    </fieldset>
  ) : (
    <div className="agent-ask__consent">
      <p className="agent-question__text">{labels.consent(ask.name, project)}</p>
      <p className="agent-ask__detail agent-ask__preview">{ask.title}</p>
      <p className="agent-ask__hint">{labels.consentHint}</p>
    </div>
  );

  return (
    <AgentNoticeCard
      key={ask.id}
      className="agent-approval agent-question agent-ask"
      noticeStyle={options.style}
      tone="yourTurn"
      provider={askProvider(ask.source) ?? ask.source}
      headline={statusInBand ? "" : t.agentNotice.headline.question}
      state={t.agentNotice.state.question}
      title={ask.name}
      titlePrefix={project}
      scrollbar={options.scrollbar}
      count={approvals.queued > 0 ? t.agent.approval.more(approvals.queued) : null}
      role="alertdialog"
      ariaLabel={`${ask.name} · ${t.agent.question.label}`}
      cardRef={cardRef}
      body={body}
      actions={<NoticeActions actions={actions} order={options.buttonOrder} showKeys={false} />}
    />
  );
}
