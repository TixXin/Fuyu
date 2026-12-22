import { todosV1 } from "@fuyu/plugin-services";
import { useCallback, useMemo, useRef } from "react";
import { useErrorText, useTranslation } from "../../i18n";
import { openDevicePrivacySettings } from "../../lib/system-permissions/api";
import { splitProjectPrefix } from "../../lib/todo-projects/prefix.ts";
import { getErrorMessage } from "../../utils/error";
import { windowServices } from "../plugin-kernel/services";
import { appendToNote } from "./settings";
import { useVoiceInput } from "./useVoiceInput";
import { VoiceInputNotice, VoiceInputNoticeActions, type VoiceDraftActions } from "./VoiceInputNotice";

type Host = {
  openSettings: (section: "voiceInput") => void;
  takeClickFocus: () => Promise<void>;
};

const todos = windowServices.get(todosV1);

function isTodosOff(error: unknown) {
  return (error as { code?: unknown } | null)?.code === "not-ready";
}

function logError(error: unknown) {
  console.error("Voice input failed", getErrorMessage(error));
}

export function useIslandVoiceInput({ openSettings, takeClickFocus }: Host) {
  const t = useTranslation().voiceInput;
  const voice = useVoiceInput();

  const errorText = useErrorText();
  const saving = useRef(false);

  const { draft, notify, complain } = voice;
  const save = useCallback((work: () => Promise<unknown>, done: string) => {
    if (saving.current) return;
    saving.current = true;
    work()
      .then(() => notify(done), (error: unknown) => complain(isTodosOff(error) ? t.todosOff : errorText(error)))
      .finally(() => { saving.current = false; });
  }, [complain, errorText, notify, t]);
  const actions = useMemo<VoiceDraftActions>(() => ({
    saveTodo: () => {
      const { title, project } = splitProjectPrefix(draft);
      if (!title) return;
      save(() => todos.add({ title, ...(project ? { project } : {}) }), t.savedTodo);
    },
    saveNote: () => {
      if (!draft.trim()) return;
      save(() => todos.note({}).then(({ note }) => todos.setNote({ note: appendToNote(note, draft) })), t.savedNote);
    },
    copy: () => {
      navigator.clipboard.writeText(draft).then(() => notify(t.copied), (error: unknown) => complain(errorText(error)));
    },
    openSettings: () => openSettings("voiceInput"),
    openPrivacy: () => { void openDevicePrivacySettings("microphone").catch(logError); },
    requestFocus: () => { void takeClickFocus().catch(logError); },
  }), [complain, draft, errorText, notify, openSettings, save, t, takeClickFocus]);

  if (!voice.view) return null;
  return {
    content: <VoiceInputNotice voice={voice} actions={actions} />,
    actions: <VoiceInputNoticeActions voice={voice} actions={actions} />,
  };
}
