import type { approvalsZh } from "./approvalsZh.ts";

export const approvalsEn: Record<keyof typeof approvalsZh, string> = {
  approvalAllowOnce: "Allow once",
  approvalAllowSession: "Allow for session",
  approvalSessionAskTitle: "Allow for this session?",
  approvalSessionAskBody: "Scope: {scope}\nSession: {session}\nComputer: {computer}\n\nExpires automatically when this session ends.",
  approvalSessionAskBodyWithRule: "Scope: {scope} ({rule})\nSession: {session}\nComputer: {computer}\n\nExpires automatically when this session ends.",
  approvalSessionRemote: "{host} (SSH host, through {computer})",
  approvalSessionConfirm: "Allow for session",
  approvalScopeChanged: "This approval changed before your confirmation arrived. Check it again.",
  approvalSessionNotGranted: "Session-wide approval isn't turned on yet. Change the grant in Fuyu on your computer: Settings → Plugins → Phone remote.",
  approvalAlreadyDecided: "This approval was already handled elsewhere.",
};
