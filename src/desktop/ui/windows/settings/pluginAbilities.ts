import type { PluginAbility } from "../../i18n/sections/settings/pluginMarket";

export interface PluginInjectList {
  required?: readonly string[];
  optional?: readonly string[];
}

const BY_SERVICE = new Map<string, readonly PluginAbility[]>([
  ["system-context/v1", ["app"]],
  ["clipboard/v1", ["clipboard", "paste"]],
  ["todos/v1", ["todos", "editTodos"]],
  ["calendar/v1", ["calendar"]],
  ["media/v1", ["media", "playback"]],
  ["agents/v1", ["agents"]],
  ["agents.transcript/v1", ["transcripts"]],
  ["agents.control/v1", ["promptAgents"]],
  ["accounts/v1", ["accounts"]],
  ["file-shelf/v1", ["fileShelf"]],
  ["mcp", ["agentTools"]],
]);

const BY_PERMISSION = new Map<string, readonly PluginAbility[]>([
  ["approvals:read", ["approvals"]],
  ["approvals:decide", ["decideApprovals"]],
  ["approvals:submit", ["submitApprovals"]],
  ["system:read", ["systemState"]],
  ["system:audio", ["volume"]],
  ["system:display", ["brightness"]],
  ["system:power", ["keepAwake"]],
  ["system:apps", ["apps"]],
  ["system:radio", ["radios"]],
  ["input:simulate", ["typing"]],
  ["mcp:client", ["mcpServers"]],
  ["pointer:region", ["pointerRegion"]],
  ["pointer:global", ["pointerGlobal"]],
  ["windows:read", ["windows"]],
  ["windows:write", ["arrangeWindows"]],
  ["clipboard:rich", ["clipboard"]],
  ["clipboard:read", ["clipboard"]],
  ["capture:screen", ["screenCapture"]],
  ["ocr:read", ["ocr"]],
  ["drag:files", ["dragFiles"]],
  ["biometrics:authenticate", ["biometrics"]],
  ["agents:transcript", ["transcripts"]],
  ["island:surface-elevated", ["islandSurfaceElevated"]],
  ["island:surface-force-reveal", ["islandSurfaceForceReveal"]],
  ["island:surface-urgent-page", ["islandSurfaceUrgentPage"]],
  ["island:surface-status", ["islandSurfaceStatus"]],
]);

const READS: readonly PluginAbility[] = ["app", "windows", "screenCapture", "ocr", "pointerGlobal", "pointerRegion", "clipboard", "transcripts", "agents", "approvals", "systemState", "calendar", "todos", "media", "fileShelf"];
const CONTROLS: readonly PluginAbility[] = ["decideApprovals", "accounts", "biometrics", "promptAgents", "agentTools", "paste", "dragFiles", "apps", "keepAwake", "volume", "brightness", "editTodos", "playback", "submitApprovals", "arrangeWindows", "radios", "typing", "mcpServers", "islandSurfaceElevated", "islandSurfaceForceReveal", "islandSurfaceUrgentPage", "islandSurfaceStatus"];

export function pluginAbilities(inject: PluginInjectList | null | undefined, permissions: readonly string[] | null | undefined): { reads: PluginAbility[]; controls: PluginAbility[] } {
  const found = new Set<PluginAbility>();
  for (const name of [...(inject?.required ?? []), ...(inject?.optional ?? [])]) BY_SERVICE.get(name)?.forEach((ability) => found.add(ability));
  for (const name of permissions ?? []) BY_PERMISSION.get(name)?.forEach((ability) => found.add(ability));
  return { reads: READS.filter((ability) => found.has(ability)), controls: CONTROLS.filter((ability) => found.has(ability)) };
}
