import type { McpFieldInput, McpServerInput, McpServerView, McpTransport } from "./api.ts";

export type McpDraftField = {
  name: string;
  value: string;
  secret: boolean;
  stored: boolean;
};

export type McpDraft = {
  id: string | null;
  name: string;
  enabled: boolean;
  transport: McpTransport;
  command: string;
  argsText: string;
  cwd: string;
  url: string;
  env: McpDraftField[];
  headers: McpDraftField[];
};

export type McpDraftProblem = "name" | "command" | "url" | "secret" | null;

export function emptyDraft(): McpDraft {
  return { id: null, name: "", enabled: true, transport: "stdio", command: "", argsText: "", cwd: "", url: "", env: [], headers: [] };
}

export function emptyField(): McpDraftField {
  return { name: "", value: "", secret: true, stored: false };
}

export function draftFromServer(server: McpServerView): McpDraft {
  const fields = (list: McpServerView["env"]) => list.map((field) => ({ name: field.name, value: field.secret ? "" : (field.value ?? ""), secret: field.secret, stored: field.secret }));
  return {
    id: server.id,
    name: server.name,
    enabled: server.enabled,
    transport: server.transport,
    command: server.command ?? "",
    argsText: server.args.join("\n"),
    cwd: server.cwd ?? "",
    url: server.url ?? "",
    env: fields(server.env),
    headers: fields(server.headers),
  };
}

function fieldsToInput(fields: McpDraftField[]): McpFieldInput[] {
  return fields
    .filter((field) => field.name.trim())
    .map((field) => ({ name: field.name.trim(), value: field.secret && field.stored && !field.value ? null : field.value, secret: field.secret }));
}

export function draftToInput(draft: McpDraft): McpServerInput {
  const stdio = draft.transport === "stdio";
  return {
    id: draft.id,
    name: draft.name.trim(),
    enabled: draft.enabled,
    transport: draft.transport,
    command: stdio ? draft.command.trim() || null : null,
    args: stdio ? draft.argsText.split(/\r?\n/).map((arg) => arg.trim()).filter(Boolean) : [],
    cwd: stdio ? draft.cwd.trim() || null : null,
    env: stdio ? fieldsToInput(draft.env) : [],
    url: stdio ? null : draft.url.trim() || null,
    headers: stdio ? [] : fieldsToInput(draft.headers),
  };
}

export function draftProblem(draft: McpDraft): McpDraftProblem {
  if (!draft.name.trim()) return "name";
  if (draft.transport === "stdio" && !draft.command.trim()) return "command";
  if (draft.transport === "http" && !/^https?:\/\/[^\s/]+/i.test(draft.url.trim())) return "url";
  const fields = draft.transport === "stdio" ? draft.env : draft.headers;
  if (fields.some((field) => field.name.trim() && field.secret && !field.stored && !field.value)) return "secret";
  return null;
}

export function serverSummary(server: McpServerView): string {
  if (server.transport === "http") return server.url ?? "";
  return [server.command ?? "", ...server.args].filter(Boolean).join(" ");
}
