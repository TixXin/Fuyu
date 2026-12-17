import type { CSSProperties, ReactNode, Ref } from "react";
import { ToggleRight } from "lucide-react";
import { useTranslation } from "../../../i18n";
import type { AgentSessionSummary } from "../api";
import { sessionHoverLines } from "../focusHint";
import { SessionElapsed } from "../SessionElapsed";
import { useAgentApprovalSettings } from "../approvals/useAgentApprovalSettings";
import { waitingFor } from "../sessionLight";
import { durationParts, isActivePhase, sessionProject, turnElapsedMs } from "../sessionList";
import { getAgentProviderLabel } from "../status";
import { AgentNoticeCard, type AgentNoticeCorner, type AgentNoticeExpand } from "./AgentNoticeCard";
import { NoticeActions } from "./NoticeActions";
import { NoticeMessage } from "./NoticeMessage";
import { approvalCommandLines, HOVER_COMMAND_LINES, hoverLineCap, messageLineCap, noticeTone, type AgentNoticeOptions } from "./noticeOptions";
import "./AgentSessionNotice.css";

function NoticeCommand({ tool, detail, lines, label }: { tool: string; detail: string | null; lines: number; label?: string }) {
  return (
    <>
      {label && <div className="agent-notice__wants">{label}</div>}
      <div className="agent-notice__tool">
        {!label && <b className="agent-notice__tool-name">{tool}</b>}
        {detail && (
          <div className="agent-notice__command" style={{ "--notice-command-lines": lines, "--notice-command-hover": HOVER_COMMAND_LINES } as CSSProperties}>
            {detail}
          </div>
        )}
      </div>
    </>
  );
}

export function AgentSessionNotice({
  session,
  options,
  model,
  count,
  icon,
  onOpen,
  onOpenAgentPage,
  expanded = false,
  onToggleExpand,
  cardRef,
  statusInBand = false,
}: {
  session: AgentSessionSummary;
  options: AgentNoticeOptions;
  model: string | null;
  count?: string | null;
  icon?: ReactNode;
  onOpen: () => void;
  onOpenAgentPage?: (() => void) | null;
  expanded?: boolean;
  onToggleExpand?: (() => void) | null;
  cardRef?: Ref<HTMLElement>;
  statusInBand?: boolean;
}) {
  const t = useTranslation();
  const copy = t.agentNotice;
  const tone = noticeTone(session);
  const project = sessionProject(session.cwd);
  const provider = getAgentProviderLabel(session.provider);
  const title = session.title ?? project ?? provider;
  const tool = session.currentTool ?? null;
  const [approvalSettings, setApprovalSettings] = useAgentApprovalSettings();
  const waiting = tone === "needs" ? waitingFor(session) : null;
  const state = waiting ? copy.state[waiting] : copy.state[tone];
  const headline = statusInBand
    ? (waiting ? "" : tone === "working" || tone === "needs" ? tool?.name ?? "" : "")
    : waiting === "question" ? copy.headline.question
    : waiting === "plan" ? t.agent.approval.plan.headline
    : tone === "working" ? copy.headline.working(tool?.name ?? null)
      : tone === "needs" ? (tool ? copy.headline.needs(tool.name) : copy.state.needs)
      : copy.headline[tone];

  let body = null;
  if (tone === "working" && tool) {
    body = <NoticeCommand tool={tool.name} detail={tool.detail} lines={options.commandLines} />;
  } else if (waiting) {
    body = tool?.detail ? (
      <NoticeMessage
        text={tool.detail}
        lines={messageLineCap(options.messageLines)}
        hoverLines={hoverLineCap(options.hoverLines)}
        maxHeight={options.maxHeight}
        expanded={expanded}
        markdown={false}
      />
    ) : null;
  } else if (tone === "needs" && tool) {
    body = <NoticeCommand tool={tool.name} detail={tool.detail ?? tool.name} lines={approvalCommandLines(options.commandLines)} label={copy.wants(tool.name)} />;
  } else if (session.lastMessage && tone !== "working" && tone !== "needs") {
    body = (
      <NoticeMessage
        text={session.lastMessage}
        lines={messageLineCap(options.messageLines)}
        hoverLines={hoverLineCap(options.hoverLines)}
        maxHeight={options.maxHeight}
        expanded={expanded}
        markdown={options.markdown}
      />
    );
  }

  const fullTitle = project && project !== title ? `${project} · ${title}` : title;
  const elapsed = turnElapsedMs(session, Date.now());
  const modelLine = [model, elapsed === null ? null : t.agent.sessions.duration(durationParts(elapsed))].filter(Boolean).join(" · ");
  const [titleLine, ...restLines] = sessionHoverLines(session, fullTitle, t.agent.sessions.hover);
  const hoverLines = options.meta === "hover" ? [titleLine, ...(modelLine ? [{ text: modelLine, muted: true }] : []), ...restLines] : null;
  const meta = options.meta === "inline" && (model || session.lastPrompt || session.turnStartedAt !== null) ? (
    <div className="agent-notice__meta">
      {model && <span>{model}</span>}
      {session.turnStartedAt !== null && <SessionElapsed session={session} always />}
      {session.lastPrompt && <span>{copy.you(session.lastPrompt)}</span>}
    </div>
  ) : null;

  const toPage = onOpenAgentPage ?? null;
  const opensPage = options.click === "page" && toPage !== null;
  const corner: AgentNoticeCorner | null = opensPage
    ? { label: copy.focusWindow, onClick: onOpen }
    : toPage ? { label: copy.openPage, onClick: toPage } : null;
  const expand: AgentNoticeExpand | null = onToggleExpand
    ? { expanded, label: expanded ? copy.restoreReading : copy.expandReading, onClick: onToggleExpand }
    : null;

  const enableIsland = tone === "needs" && !approvalSettings.onIsland ? (
    <NoticeActions
      actions={[{ id: "island", label: copy.islandOff.enable, icon: ToggleRight, hint: copy.islandOff.hint, onClick: () => setApprovalSettings((current) => ({ ...current, onIsland: true })) }]}
      order={options.buttonOrder}
      showKeys={false}
    />
  ) : undefined;

  return (
    <AgentNoticeCard
      noticeStyle={options.style}
      tone={tone}
      provider={session.provider}
      headline={headline}
      state={state}
      title={title}
      titlePrefix={session.remoteHost ?? null}
      scrollbar={options.scrollbar}
      count={count}
      icon={icon}
      compacting={session.compacting === true}
      meta={meta}
      body={body}
      actions={enableIsland}
      hoverLines={hoverLines}
      onOpen={opensPage ? toPage : onOpen}
      corner={corner}
      expand={expand}
      ariaLabel={`${fullTitle} · ${isActivePhase(session.phase) ? state : headline}`}
      cardRef={cardRef}
    />
  );
}
