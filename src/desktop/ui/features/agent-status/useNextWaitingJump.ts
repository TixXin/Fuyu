import { useEffect, useLayoutEffect, useRef } from "react";
import { agentsV1, remindersV1 } from "@fuyu/plugin-services";
import { useTranslation } from "../../i18n";
import { windowServices } from "../plugin-kernel/services";
import { focusAgentWindow, type AgentSessionSummary } from "./api";
import { nextWaitingSession } from "./statusGroups";
import { isTestSession } from "./testNotice";
import { sessionKey } from "./unseen";
import type { UnseenSessions } from "./useUnseenSessions";

const agents = windowServices.get(agentsV1);
const reminders = windowServices.get(remindersV1);

type NextWaitingOptions = {
  sessions: AgentSessionSummary[];
  unseen: UnseenSessions;
  enabled: boolean;
  openAgentPage: () => void;
};

export function useNextWaitingJump({ sessions, unseen, enabled, openAgentPage }: NextWaitingOptions) {
  const t = useTranslation();
  const lastKey = useRef<string | null>(null);
  const latest = useRef({ sessions, unseen, enabled, openAgentPage, noneText: t.agent.sessions.noneWaiting });
  useLayoutEffect(() => {
    latest.current = { sessions, unseen, enabled, openAgentPage, noneText: t.agent.sessions.noneWaiting };
  });

  useEffect(() => {
    const jump = () => {
      const current = latest.current;
      if (!current.enabled) return;
      const next = nextWaitingSession(current.sessions.filter((session) => !isTestSession(session)), lastKey.current);
      if (!next) {
        lastKey.current = null;
        const shown = windowServices.has(remindersV1.name)
          ? reminders.push({ id: "agents-none-waiting", source: "agents", icon: "bell", title: current.noneText, snoozable: false }).then(() => true)
          : Promise.resolve(false);
        void shown.catch(() => false).then((pushed) => {
          if (!pushed) latest.current.openAgentPage();
        });
        return;
      }
      lastKey.current = sessionKey(next);
      current.unseen.markSeen(next);
      void focusAgentWindow(next.provider, next.cwd, next.title, next.remoteHost ? "" : next.sessionId)
        .then((found) => {
          if (!found) latest.current.openAgentPage();
        })
        .catch((error: unknown) => {
          console.error("Failed to focus the waiting agent window", error);
          latest.current.openAgentPage();
        });
    };
    const off = agents.on("nextWaiting", jump);
    return () => void off();
  }, []);
}
