import type { AgentSessionSummary } from "../api";
import type { AgentSessionView } from "../agentSettings";
import { listedSubagents } from "../AgentSubagents";
import { sessionLight } from "../sessionLight";
import { sessionProject } from "../sessionList";
import { sessionKey } from "../unseen";

export function buildSessionMotionEntries({
  view,
  arranged,
  shownChildren,
  isSubagentsOpen,
  noProjectLabel,
}: {
  view: AgentSessionView;
  arranged: readonly { key: string; heading: boolean; sessions: readonly AgentSessionSummary[] }[];
  shownChildren: (key: string) => readonly { session: AgentSessionSummary }[];
  isSubagentsOpen: (key: string) => boolean;
  noProjectLabel: string;
}) {
  if (view === "projects") {
    const seen = new Set<string>();
    return arranged.flatMap(({ sessions: members }) =>
      members.flatMap((session) => {
        const name = sessionProject(session.cwd) ?? noProjectLabel;
        const host = session.remoteHost ?? null;
        const projKey = `proj:${host ?? ""}::${name}`;
        const head = seen.has(projKey) ? [] : (seen.add(projKey), [{ key: projKey }]);
        return [...head, { key: sessionKey(session), light: sessionLight(session), open: isSubagentsOpen(sessionKey(session)) ? listedSubagents(session).length : 0 }];
      }),
    );
  }
  return arranged.flatMap(({ key, heading, sessions: members }) => [
    ...(heading ? [{ key: `group:${key}` }] : []),
    ...members.flatMap((root) => [root, ...shownChildren(sessionKey(root)).map((child) => child.session)]).map((session) => ({
      key: sessionKey(session),
      light: sessionLight(session),
      open: isSubagentsOpen(sessionKey(session)) ? listedSubagents(session).length : 0,
    })),
  ]);
}
