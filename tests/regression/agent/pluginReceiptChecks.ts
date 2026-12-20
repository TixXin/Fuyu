import { act } from "react";
import { emit } from "@tauri-apps/api/event";
import type { AgentApprovalRequest } from "../../../src/desktop/ui/features/agent-status/approvals/api";

export async function checkPluginReceipts(page: {
  idOf: (name: string) => number;
  request: (name: string, sessionId: string, extra?: Partial<AgentApprovalRequest>) => AgentApprovalRequest;
  send: (item: AgentApprovalRequest) => Promise<unknown>;
  current: () => string | null;
  islandMode: () => "collapsed" | "expanded";
  revokedGrants: string[];
  button: (label: string) => HTMLButtonElement | undefined;
  click: (target: HTMLElement | undefined) => Promise<unknown>;
  until: (ready: () => boolean) => Promise<unknown>;
  check: (condition: unknown, label: string) => void;
  drinkQuestion: unknown;
}) {
  await page.send(page.request("p-plugin", "s1"));
  await page.until(() => page.islandMode() === "expanded" && page.current() === "p-plugin");
  await act(async () => {
    await emit("agent-approval-closed", {
      id: page.idOf("p-plugin"),
      reason: "decided",
      decision: "allow",
      decidedBy: { kind: "plugin", pluginId: "@ann/auto-guard", displayName: "自动守卫" },
    });
  });
  await page.until(() => Boolean(document.querySelector("#fixture [data-plugin-receipt='@ann/auto-guard']")));
  const receiptBadge = document.querySelector<HTMLElement>("#fixture [data-plugin-receipt='@ann/auto-guard']");
  page.check(
    receiptBadge?.dataset.pluginDecision === "allow"
      && receiptBadge.textContent?.includes("自动守卫")
      && Boolean(document.querySelector("#fixture .agent-approval__preview")),
    "正在查看的原卡被插件裁决时，回执卡覆盖原卡并标明插件名与命令预览",
  );
  await page.click(page.button("撤销授权"));
  await page.until(() => page.revokedGrants.includes("@ann/auto-guard:null") && page.islandMode() === "collapsed");
  page.check(page.revokedGrants.includes("@ann/auto-guard:null") && page.islandMode() === "collapsed", "回执卡点「撤销授权」立即撤销该插件权限并收起卡片");

  const fastReq = page.request("p-fast", "s1", { toolInput: { command: "echo fast-plugin" } });
  await act(async () => {
    await emit("agent-approval-closed", {
      id: fastReq.id,
      reason: "decided",
      decision: "deny",
      decidedBy: { kind: "plugin", pluginId: "@ann/fast-guard", displayName: "极速守卫" },
      request: fastReq,
    });
  });
  await page.until(() => Boolean(document.querySelector("#fixture [data-plugin-receipt='@ann/fast-guard']")));
  const fastBadge = document.querySelector<HTMLElement>("#fixture [data-plugin-receipt='@ann/fast-guard']");
  page.check(
    fastBadge?.dataset.pluginDecision === "deny"
      && fastBadge.textContent?.includes("极速守卫")
      && Boolean(document.querySelector("#fixture .agent-approval__preview")?.textContent?.includes("echo fast-plugin")),
    "插件在卡片打开前已完成裁决时，仍附带原命令预览弹出拒绝回执卡",
  );
  await page.click(page.button("知道了"));
  await page.until(() => page.current() === null && page.islandMode() === "collapsed");
  page.check(page.current() === null && page.islandMode() === "collapsed", "回执卡点「知道了」立即关闭并收起岛屿");

  const sessionReq = page.request("p-session", "s1", { toolInput: { command: "npm test" } });
  await act(async () => {
    await emit("agent-approval-closed", {
      id: sessionReq.id,
      reason: "decided",
      decision: "allowSession",
      decidedBy: { kind: "plugin", pluginId: "@fuyu/mobile-bridge", displayName: "手机远控" },
      request: sessionReq,
    });
  });
  await page.until(() => Boolean(document.querySelector("#fixture [data-plugin-receipt='@fuyu/mobile-bridge']")));
  const sessionBadge = document.querySelector<HTMLElement>("#fixture [data-plugin-receipt='@fuyu/mobile-bridge']");
  page.check(sessionBadge?.dataset.pluginDecision === "allowSession" && sessionBadge.textContent?.includes("已允许（本会话）"), "按会话放行的插件裁决显示本会话回执标签");
  await page.click(page.button("知道了"));
  await page.until(() => page.current() === null && page.islandMode() === "collapsed");

  await page.send(page.request("p-question", "s1", { kind: "question", toolName: "AskUserQuestion", toolInput: { questions: [page.drinkQuestion] } }));
  await page.until(() => page.islandMode() === "expanded" && page.current() === "p-question");
  await act(async () => {
    await emit("agent-approval-closed", {
      id: page.idOf("p-question"),
      reason: "decided",
      decision: "answer",
      decidedBy: { kind: "plugin", pluginId: "@fuyu/mobile-bridge", displayName: "手机远控" },
    });
  });
  await page.until(() => Boolean(document.querySelector("#fixture .agent-question [data-plugin-receipt='@fuyu/mobile-bridge']")));
  const qBadge = document.querySelector<HTMLElement>("#fixture .agent-question [data-plugin-receipt='@fuyu/mobile-bridge']");
  page.check(
    qBadge?.dataset.pluginDecision === "answer"
      && qBadge.textContent?.includes("手机远控")
      && qBadge.textContent?.includes("已回答")
      && !document.querySelector("#fixture .agent-question__other")
      && !document.querySelector("#fixture .agent-approval__preview"),
    "手机回答正在显示的提问卡时，回执卡标明「由插件「手机远控」已回答」且保留提问视图只读展示",
  );
  await page.click(page.button("知道了"));
  await page.until(() => page.current() === null && page.islandMode() === "collapsed");

  const fastQuestion = page.request("p-question-fast", "s1", { kind: "question", toolName: "AskUserQuestion", toolInput: { questions: [page.drinkQuestion] } });
  await act(async () => {
    await emit("agent-approval-closed", {
      id: fastQuestion.id,
      reason: "decided",
      decision: "answer",
      decidedBy: { kind: "plugin", pluginId: "@fuyu/mobile-bridge", displayName: "手机远控" },
      request: fastQuestion,
    });
  });
  await page.until(() => Boolean(document.querySelector("#fixture .agent-question [data-plugin-receipt='@fuyu/mobile-bridge']")));
  const fastQBadge = document.querySelector<HTMLElement>("#fixture .agent-question [data-plugin-receipt='@fuyu/mobile-bridge']");
  page.check(
    fastQBadge?.dataset.pluginDecision === "answer"
      && fastQBadge.textContent?.includes("已回答")
      && Boolean(document.querySelector("#fixture .agent-question__text")?.textContent?.includes("饮品")),
    "卡片未打开时手机直接回答提问，仍弹出带原问题内容的已回答回执卡",
  );
  await page.click(page.button("撤销授权"));
  await page.until(() => page.revokedGrants.includes("@fuyu/mobile-bridge:null") && page.islandMode() === "collapsed");
}
