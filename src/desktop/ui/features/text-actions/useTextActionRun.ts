import { useCallback, useEffect, useRef, useState } from "react";
import { aiV1, textActionsV1, translatorV1, type AiStatus } from "@fuyu/plugin-services";
import { windowServices } from "../plugin-kernel/services";
import { aiRequestFor, failureOf, type ActionFailure, type AiActionId } from "./actions.ts";

const ai = windowServices.get(aiV1);
const translator = windowServices.get(translatorV1);
const textActions = windowServices.get(textActionsV1);

export type ActionResult = {
  action: string;
  state: "running" | "done" | "failed";
  text: string;
  markdown: boolean;
  local: boolean | null;
  failure: ActionFailure | null;
};

export type AiReadiness = AiStatus | { failure: ActionFailure } | null;

export function useTextActionRun(active: boolean, openedAt: number) {
  const [result, setResult] = useState<ActionResult | null>(null);
  const [readiness, setReadiness] = useState<AiReadiness>(null);
  const request = useRef(0);
  const running = useRef<AbortController | null>(null);

  useEffect(() => {
    const id = ++request.current;
    setResult(null);
    setReadiness(null);
    if (!active) return undefined;
    ai.status({}).then(
      (status) => { if (id === request.current) setReadiness(status); },
      (error: unknown) => { if (id === request.current) setReadiness({ failure: failureOf(error) }); },
    );
    return () => running.current?.abort();
  }, [active, openedAt]);

  const begin = useCallback((action: string, markdown: boolean) => {
    const id = ++request.current;
    running.current?.abort();
    const controller = new AbortController();
    running.current = controller;
    setResult({ action, state: "running", text: "", markdown, local: null, failure: null });
    const update = (change: (current: ActionResult) => ActionResult | null) => {
      if (id === request.current) setResult((current) => (current ? change(current) : current));
    };
    const fail = (error: unknown) => update((current) => ({ ...current, state: "failed", failure: failureOf(error) }));
    return { update, fail, signal: controller.signal };
  }, []);

  const translate = useCallback((text: string) => {
    const { update, fail } = begin("translate", false);
    translator.translate({ text }).then((answer) => update((current) => ({ ...current, state: "done", text: answer.text })), fail);
  }, [begin]);

  const askAi = useCallback((action: AiActionId, text: string, locale: "zh" | "en") => {
    const { update, fail, signal } = begin(action, true);
    ai.ask(aiRequestFor(action, text, locale), { signal, onProgress: ({ piece }) => update((current) => ({ ...current, text: current.text + piece })) }).then(
      (answer) => update((current) => ({ ...current, state: "done", text: answer.text, local: answer.local })),
      fail,
    );
  }, [begin]);

  const runPlugin = useCallback((id: string, text: string, locale: "zh" | "en", onEmpty: () => void) => {
    const { update, fail } = begin(`plugin:${id}`, false);
    textActions.run({ id, text, locale }).then((answer) => {
      if (answer.text === null) {
        update(() => null);
        onEmpty();
        return;
      }
      update((current) => ({ ...current, state: "done", text: answer.text ?? "" }));
    }, fail);
  }, [begin]);

  const clear = useCallback(() => {
    request.current += 1;
    running.current?.abort();
    setResult(null);
  }, []);

  return { result, readiness, translate, askAi, runPlugin, clear };
}
