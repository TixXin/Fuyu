import type { ActionEntry, ActionImportSource } from "@fuyu/plugin-services";
import type { ActionRequest } from "../api.ts";
import { checkActionText, type ActionCheck } from "./validator.ts";

export type ImportOffer =
  | { kind: "install"; id: string }
  | {
      kind: "import";
      from: ActionImportSource;
      fileName: string | null;
      check: ActionCheck;
      doc: Record<string, unknown> | null;
      replaces: ActionEntry | null;
    };

export const isActionFileName = (name: string) => {
  const lower = name.toLowerCase();
  return lower.endsWith(".fuyuaction") || (lower.endsWith(".json") && lower.includes(".fuyu-action"));
};

export function importOfferOf(request: ActionRequest, entries: readonly ActionEntry[]): ImportOffer {
  if (request.kind === "install") return { kind: "install", id: request.id };
  const text = request.text.replace(/^﻿/, "");
  const check = checkActionText(text);
  const doc = check.ok ? (JSON.parse(text) as Record<string, unknown>) : null;
  const id = typeof doc?.id === "string" ? doc.id : null;
  return {
    kind: "import",
    from: request.kind,
    fileName: request.kind === "file" ? request.fileName : null,
    check,
    doc,
    replaces: (id && entries.find((entry) => entry.id === id)) || null,
  };
}
