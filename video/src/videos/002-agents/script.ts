import type { AgentApprovalRequest } from "../../../../src/desktop/ui/features/agent-status/approvals/api";
import type { AgentSessionSummary } from "../../../../src/desktop/ui/features/agent-status/api";
import durations from "../../../assets/voice/002-agents/durations.json";
import type { Director } from "../../stage/director";
import { island } from "../../stage/island";
import { sound } from "../../stage/sound";
import { FORMAT, ZOOM, hideCaption, moveCamera, showCaption, stage } from "../../stage/stageState";
import type { Lang } from "../types";
import { copyFor, type Copy } from "./copy";
import narration from "./narration.json";

type Line = keyof typeof narration.zh;
const LINES: Line[] = ["l1", "l2", "l3", "l4", "l5", "l6"];
const GAP = 480;
const LEAD = 600;
const TAIL = 1800;

export function beats(lang: Lang) {
  const starts = {} as Record<Line, number>;
  let at = LEAD;
  for (const line of LINES) {
    starts[line] = at;
    at += durations[lang][line] + GAP;
  }
  return { starts, total: at - GAP + TAIL };
}

function patchSession(id: string, patch: Partial<AgentSessionSummary>) {
  const world = island.world();
  world.sessions = world.sessions.map((session) => session.sessionId === id ? { ...session, ...patch, updatedAt: Date.now() } : session);
}

async function approvalArrives(copy: Copy) {
  patchSession("s1", { phase: "waiting" });
  const request: AgentApprovalRequest = {
    id: 7, kind: "permission", agent: "claudeCode", sessionId: "s1", cwd: "E:\\Projects\\fuyu", toolName: "Bash",
    toolInput: { command: "pnpm test:regression clipboard", description: copy.approvalNote },
    permissionSuggestions: null, receivedAt: Date.now(),
  };
  island.world().approvals = [request];
  sound("approval");
  await island.emit("agent-approval-requested", request);
}

export function script(director: Director, lang: Lang) {
  const copy = copyFor(lang);
  const { at } = director;
  const { starts } = beats(lang);
  const dur = durations[lang];
  const panelZoom = FORMAT === "vertical" ? 1.14 : ZOOM.panel;
  const say = (line: Line, caption?: [string, string] | string) => at(starts[line], () => {
    sound(`voice:${line}`);
    if (typeof caption === "string") showCaption("", caption);
    else if (caption) showCaption(caption[0], caption[1]);
  });

  say("l1", copy.hook);
  say("l2", [copy.watch[0], copy.watch[1]]);
  say("l3", [copy.approve[0], copy.approve[1]]);
  say("l4", [copy.sessions[0], copy.sessions[1]]);
  say("l5", [copy.jump[0], copy.jump[1]]);
  say("l6");

  at(100, () => stage.set({ clutter: "in", title: copy.title }));

  at(starts.l2 - 200, () => {
    sound("start");
    stage.set({ islandVisible: true, clutter: "back" });
  });
  at(starts.l2 + 150, () => moveCamera(ZOOM.bar, 900));

  at(starts.l3 - 250, () => moveCamera(panelZoom, 700));
  at(starts.l3 - 100, () => approvalArrives(copy));
  at(starts.l3 + Math.round(dur.l3 * 0.62), () => island.click(".agent-notice__button--allow", 0, 650));
  at(starts.l3 + Math.round(dur.l3 * 0.62) + 760, () => sound("ack"));
  at(starts.l3 + Math.round(dur.l3 * 0.62) + 860, () => {
    patchSession("s1", { phase: "running", currentTool: { name: "Bash", detail: "pnpm test:regression clipboard" } });
    island.hideCursor();
  });

  at(starts.l4 - 200, () => island.click(".island__open-button", 0, 580));
  at(starts.l4 + 700, () => island.hideCursor());
  at(starts.l4 + Math.round(dur.l4 * 0.55), () => {
    sound("complete");
    patchSession("s2", { phase: "completed", currentTool: null });
  });

  at(starts.l5 + 150, () => island.click("[data-session-key='claudeCode:s1'] .agent-session", 0, 650));
  at(starts.l5 + 950, () => {
    stage.set({ clutter: "front" });
    void island.click(".island__collapse-target", 0, 1);
  });
  at(starts.l5 + 1250, () => {
    island.hideCursor();
    moveCamera(1, 900);
  });

  at(starts.l6 - 250, hideCaption);
  at(starts.l6 - 50, () => {
    sound("complete");
    stage.set({ dim: 0.78, endCard: true, clutter: "absorbed", title: "" });
  });
}
