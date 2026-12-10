import { ccConnectV1 } from "../../../lib/cc-connect/service";
import { getUserIdleSeconds, isSessionLocked } from "../../../lib/api";
import { windowServices } from "../../plugin-kernel/services";
import type { AgentAlert, AgentAlertKind } from "../alerts";
import { sessionProject } from "../sessionList";
import { AGENT_PROVIDER_LABELS } from "../status";
import { getAgentPushDetail, NO_PUSH_DETAIL, sendBarkPush } from "./api";
import { ccConnectText, pushBody, takeoverCommands } from "./pushText";
import { LOCAL_HOST, pushRoute, type AgentPushSettings } from "./storage";

export const PUSH_GROUP = "Fuyu";

const ccConnect = windowServices.get(ccConnectV1);

export function sendCcConnect(host: string, project: string, key: string, text: string) {
  return ccConnect.send({ host, project, key, text });
}

export type PushLabels = {
  kinds: Record<Exclude<AgentAlertKind, "started">, (agent: string) => string>;
  takeover: string;
};

export async function isAway(minutes: number) {
  if (minutes === 0) return true;
  const [locked, idle] = await Promise.all([isSessionLocked().catch(() => false), getUserIdleSeconds().catch(() => null)]);
  return locked || idle === null || idle >= minutes * 60;
}

export async function sendPush({ kind, session }: AgentAlert, push: AgentPushSettings, labels: PushLabels) {
  if (kind === "started") return;
  const host = session.remoteHost ?? LOCAL_HOST;
  if (push.mutedHosts.includes(host)) return;
  const agent = AGENT_PROVIDER_LABELS[session.provider];
  const title = session.title ?? sessionProject(session.cwd) ?? agent;
  if (push.channel === "bark") return sendBarkPush(push.server, title, labels.kinds[kind](agent), PUSH_GROUP);

  if (!windowServices.has(ccConnectV1.name)) throw new Error("The cc-connect plugin is off.");
  const detail = await getAgentPushDetail(session.provider, session.sessionId, session.remoteHost ?? null).catch(() => NO_PUSH_DETAIL);
  if (detail.entrypoint === "sdk-cli") return;
  const heading = `${session.remoteHost ? `${session.remoteHost} · ` : ""}${title} · ${labels.kinds[kind](agent)}`;
  const body = pushBody({ kind, session }, detail);
  const route = pushRoute(push, host);
  const results = await Promise.allSettled(
    route.chats.map(({ project, key, agent: projectAgent }) => {
      const commands = route.takeover ? takeoverCommands(session, projectAgent) : [];
      const text = ccConnectText(heading, body, commands, labels.takeover, key.split(":")[0]);
      return sendCcConnect(route.via, project, key, text);
    }),
  );
  const failed = results.find((result) => result.status === "rejected");
  if (failed) throw failed.reason;
}

export async function sendNoticePush(title: string, body: string, push: AgentPushSettings, { immediate = false }: { immediate?: boolean } = {}) {
  if (!push.enabled) return;
  if (!immediate) {
    const away = await isAway(push.awayMinutes);
    if (!away) return;
  }
  if (push.channel === "bark") {
    return sendBarkPush(push.server, title, body, PUSH_GROUP);
  }
  if (!windowServices.has(ccConnectV1.name)) return;
  const targets = Object.entries(push.ccConnect)
    .filter(([host, entry]) => !push.mutedHosts.includes(host) && !entry.viaLocal)
    .flatMap(([host, entry]) => entry.chats.map((chat) => ({ ...chat, host })));
  if (targets.length === 0) return;
  const text = ccConnectText(title, body, [], "", targets[0].key.split(":")[0]);
  const results = await Promise.allSettled(
    targets.map(({ host, project, key }) => sendCcConnect(host, project, key, text)),
  );
  const failed = results.find((result) => result.status === "rejected");
  if (failed) throw failed.reason;
}
