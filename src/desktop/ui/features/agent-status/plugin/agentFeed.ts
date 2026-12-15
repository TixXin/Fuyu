import type { AgentsChanged, AgentSessions } from "@fuyu/plugin-services";
import { createRunnerStore } from "../../plugin-kernel/runnerStore.ts";
import type { AgentSessionSummary, ExternalAgentStatus } from "../api";
import { createAgentsFeed } from "../host/agentsFeed.mjs";
import { reportEntry, sessionEntry } from "../host/answers.mjs";
import { agentSources } from "../host/sources.mjs";
import { sessionLight } from "../sessionLight.ts";
import { sessionKey } from "../unseen.ts";

type Announce = (feed: AgentSessions) => void;
type SourceReaders = {
  mergeSessions: (base: AgentSessions) => Promise<AgentSessions>;
  subscribe: (listener: () => void) => () => void;
};

export const agentFeed = createRunnerStore<AgentSessions | null>(null);

const listeners = new Set<Announce>();

export function onAgentsChanged(listener: Announce) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function announceAgentsChanged(feed: AgentSessions) {
  for (const listener of [...listeners]) {
    listener(feed);
  }
}

export function watchWindowAgentsFeed(options: {
  getBase?: () => AgentSessions | null;
  sources?: SourceReaders;
  emit: (event: Required<AgentsChanged>) => void;
  settleMs?: number;
}) {
  const getBase = options.getBase ?? (() => agentFeed.get());
  const sources = options.sources ?? agentSources;
  const feed = createAgentsFeed({
    read: () => sources.mergeSessions(getBase() ?? { sessions: [], others: [] }),
    emit: options.emit,
    ...(options.settleMs === undefined ? {} : { settleMs: options.settleMs }),
  });
  feed.setActive(true);
  const offFeed = onAgentsChanged(() => feed.signal());
  const offSources = sources.subscribe(() => feed.signal());
  return {
    setActive: (next: boolean) => feed.setActive(next),
    stop: () => {
      offFeed();
      offSources();
      feed.stop();
    },
  };
}

export function agentFeedOf(
  sessions: readonly AgentSessionSummary[],
  listed: readonly AgentSessionSummary[],
  unseen: ReadonlySet<string>,
  others: readonly ExternalAgentStatus[] | undefined,
): AgentSessions {
  const shown = new Set(listed.map(sessionKey));
  return {
    sessions: sessions.map((session) => {
      const key = sessionKey(session);
      return sessionEntry(session, { listed: shown.has(key), unseen: unseen.has(key), light: sessionLight(session) });
    }),
    others: (others ?? []).map(reportEntry),
  };
}
