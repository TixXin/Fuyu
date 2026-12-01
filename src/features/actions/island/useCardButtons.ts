import { useCallback, useEffect, useRef, useState } from "react";
import { clipboardV1, todosV1 } from "@fuyu/plugin-services";
import { windowServices } from "../../plugin-kernel/services";
import { firstLine, type CardButton } from "./runModel.ts";

const clipboard = windowServices.get(clipboardV1);
const todos = windowServices.get(todosV1);
const NOTE_MS = 2200;

export type ButtonNote = { button: CardButton; ok: boolean } | null;

export function runCardButton(button: CardButton, text: string): Promise<unknown> {
  if (button === "copy") return clipboard.copyText({ text });
  if (button === "paste") return clipboard.pasteText({ text });
  const title = firstLine(text, 200);
  return todos.add(title === text.trim() ? { title } : { title, note: text });
}

export function useCardButtons(text: string) {
  const [note, setNote] = useState<ButtonNote>(null);
  const timer = useRef(0);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const press = useCallback((button: CardButton) => {
    const done = (ok: boolean) => {
      setNote({ button, ok });
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setNote(null), NOTE_MS);
    };
    void runCardButton(button, text).then(() => done(true), () => done(false));
  }, [text]);
  return { note, press };
}
