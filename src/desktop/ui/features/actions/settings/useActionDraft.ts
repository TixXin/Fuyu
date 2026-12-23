import { useCallback, useMemo, useState } from "react";
import type { ActionEntry } from "@fuyu/plugin-services";
import { parseJsonDraft, toDraft, type DraftDoc } from "./draft.ts";
import { actionsClient } from "./useActionList.ts";
import { checkAction, type ActionProblem } from "./validator.ts";

export type DraftMode = "form" | "json";
export type SaveState = { phase: "idle" } | { phase: "saving" } | { phase: "saved" } | { phase: "failed"; failure: unknown; problems: ActionProblem[] };

const serialize = (value: unknown) => `${JSON.stringify(value, null, 2)}\n`;

function problemsOf(failure: unknown): ActionProblem[] {
  const data = typeof failure === "object" && failure !== null ? (failure as { data?: { errors?: unknown } }).data : undefined;
  const errors = Array.isArray(data?.errors) ? data.errors : [];
  return errors.filter((item): item is ActionProblem => typeof item?.path === "string" && typeof item?.message === "string");
}

export function useActionDraft(initial: DraftDoc, isNew: boolean) {
  const [doc, setDoc] = useState<DraftDoc>(initial);
  const [saved, setSaved] = useState(() => (isNew ? "" : serialize(initial)));
  const [mode, setModeState] = useState<DraftMode>("form");
  const [jsonText, setJsonText] = useState("");
  const [jsonError, setJsonError] = useState<string | null>(null);
  const [save, setSave] = useState<SaveState>({ phase: "idle" });

  const value = useMemo<Record<string, unknown> | null>(() => {
    if (mode === "form") return doc;
    return parseJsonDraft(jsonText).value;
  }, [doc, jsonText, mode]);

  const check = useMemo(() => (value ? checkAction(value) : null), [value]);
  const dirty = value ? serialize(value) !== saved : true;

  const update = useCallback((change: (current: DraftDoc) => DraftDoc) => {
    setDoc(change);
    setSave((now) => (now.phase === "saving" ? now : { phase: "idle" }));
  }, []);

  const editJson = useCallback((text: string) => {
    setJsonText(text);
    setJsonError(parseJsonDraft(text).error);
    setSave((now) => (now.phase === "saving" ? now : { phase: "idle" }));
  }, []);

  const setMode = useCallback(
    (next: DraftMode) => {
      if (next === mode) return;
      if (next === "json") {
        setJsonText(serialize(doc));
        setJsonError(null);
        setModeState("json");
        return;
      }
      const parsed = parseJsonDraft(jsonText);
      if (!parsed.value) {
        setJsonError(parsed.error);
        return;
      }
      setDoc(toDraft(parsed.value));
      setModeState("form");
    },
    [doc, jsonText, mode],
  );

  const persist = useCallback(async (): Promise<ActionEntry | null> => {
    if (!value) return null;
    setSave({ phase: "saving" });
    try {
      const entry = await actionsClient.save({ doc: value });
      setSaved(serialize(entry.doc));
      setDoc((now) => (now === doc ? toDraft(entry.doc) : now));
      if (mode === "json") setJsonText((now) => (now === jsonText ? serialize(entry.doc) : now));
      setSave({ phase: "saved" });
      return entry;
    } catch (failure) {
      setSave({ phase: "failed", failure, problems: problemsOf(failure) });
      return null;
    }
  }, [doc, jsonText, mode, value]);

  return { doc, value, check, dirty, mode, jsonText, jsonError, save, update, editJson, setMode, persist };
}
