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
  const savingAt = useRef(-1);

  const { draft, stamp, saving, notify, complain } = voice;
  const save = useCallback((work: () => Promise<unknown>, done: string) => {
    const at = stamp();
    if (savingAt.current === at) return;
    savingAt.current = at;
    saving();
    work()
      .then(() => notify(done, at), (error: unknown) => complain(isTodosOff(error) ? t.todosOff : errorText(error), at))
      .finally(() => {
        if (savingAt.current === at) savingAt.current = -1;
      });
  }, [complain, errorText, notify, saving, stamp, t]);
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
      if (!draft.trim()) return;
      save(() => navigator.clipboard.writeText(draft), t.copied);
    },
    openSettings: () => openSettings("voiceInput"),
    openPrivacy: () => { void openDevicePrivacySettings("microphone").catch(logError); },
    requestFocus: () => { void takeClickFocus().catch(logError); },
  }), [draft, openSettings, save, t, takeClickFocus]);

  if (!voice.view) return null;
  return {
    content: <VoiceInputNotice voice={voice} actions={actions} />,
    actions: <VoiceInputNoticeActions voice={voice} actions={actions} />,
  };
}
