import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { actionsV1, type ActionRunParams, type ActionRunResult, type ActionSurfaceName } from "@fuyu/plugin-services";
import { useLocale, useTranslation } from "../../../i18n";
import { windowServices } from "../../plugin-kernel/services";
import { docOf } from "./picksStore.ts";
import { cardOf, langOf, promptOf, titleOf, type ActionCard, type ActionPrompt, type ParamValues } from "./runModel.ts";
import { useActionCard } from "./useActionCard.ts";

const actions = windowServices.get(actionsV1);
const QUIET_SURFACES = new Set<ActionSurfaceName>(["clipboard", "selection"]);

export type ActionRunning = { runId: string; actionId: string; title: string; step: number | null; surface: ActionSurfaceName };

export type ActionsIsland = {
  prompt: ActionPrompt | null;
  running: ActionRunning | null;
  card: ActionCard | null;
  submitting: boolean;
  secretFailed: boolean;
  start: (id: string) => void;
  answerParams: (values: ParamValues) => void;
  answerSecrets: (values: Record<string, string>) => void;
  confirm: (always: boolean) => void;
  dismissPrompt: () => void;
  cancel: () => void;
  dismissCard: () => void;
  holdCard: () => void;
  releaseCard: () => void;
  openPage: () => void;
};

const newRunId = () => `island-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;

function failure(error: unknown, actionId: string, title: string): ActionCard {
  const value = (error ?? {}) as { code?: unknown; message?: unknown };
  const code = typeof value.code === "string" ? value.code : "failed";
  const message = typeof value.message === "string" ? value.message : String(error);
  return { kind: "failed", key: newRunId(), actionId, title, step: 0, type: "start", code, message, plugin: null };
}

export function useActionRuns(openPage: () => void): ActionsIsland {
  const { locale } = useLocale();
  const lang = langOf(locale);
  const langRef = useRef(lang);
  langRef.current = lang;
  const unnamedRef = useRef("");
  unnamedRef.current = useTranslation().actions.error.unnamed;
  const [prompt, setPrompt] = useState<ActionPrompt | null>(null);
  const [running, setRunning] = useState<ActionRunning | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [secretFailed, setSecretFailed] = useState(false);
  const { card, show: showCard, dismiss: dismissCard, hold: holdCard, release: releaseCard } = useActionCard();
  const own = useRef(new Set<string>());
  const openRef = useRef(openPage);
  openRef.current = openPage;

  const titles = useRef(new Map<string, string>());
  const titleFor = useCallback((id: string) => {
    const title = titleOf(docOf(id), langRef.current);
    if (title) titles.current.set(id, title);
    return title || (titles.current.get(id) ?? unnamedRef.current);
  }, []);

  const settle = useCallback((result: ActionRunResult, surface: ActionSurfaceName, params?: ParamValues) => {
    const title = titleFor(result.actionId);
    const asked = promptOf(result, { title, surface, params }, langRef.current);
    if (asked) {
      setSecretFailed(false);
      setPrompt(asked);
      openRef.current();
      return;
    }
    const next = cardOf(result, title, langRef.current);
    if (next) showCard(next);
  }, [showCard, titleFor]);

  const launch = useCallback(async (call: Omit<ActionRunParams, "runId">) => {
    const runId = newRunId();
    const surface = call.surface ?? "island";
    const title = titleFor(call.id);
    own.current.add(runId);
    setRunning({ runId, actionId: call.id, title, step: null, surface });
    try {
      settle(await actions.run({ ...call, surface, runId }), surface, call.params);
    } catch (error) {
      showCard(failure(error, call.id, title));
    } finally {
      own.current.delete(runId);
      setRunning((now) => (now?.runId === runId ? null : now));
    }
  }, [settle, showCard, titleFor]);

  useEffect(() => {
    const off = actions.on("run", (event) => {
      if (event.surface === "settings") return;
      if (event.surface === "schedule") {
        if (event.state === "running") {
          titleFor(event.actionId);
          return;
        }
        const result = event.result;
        if (!result) return;
        if (result.state === "failed") {
          if (event.notifyOnFailure === false) return;
          const next = cardOf(result, titleFor(result.actionId), langRef.current);
          if (next) showCard(next);
          return;
        }
        if (result.state.startsWith("needs-")) {
          if (event.notifyOnFailure === false) return;
          showCard({
            kind: "failed",
            key: result.runId,
            actionId: result.actionId,
            title: titleFor(result.actionId),
            step: 0,
            type: "schedule",
            code: result.state,
            message: result.state === "needs-secrets" ? (result.secrets ?? []).join(", ") : result.state,
            plugin: null,
          });
          return;
        }
        if (result.state === "done" && result.shown.length > 0) {
          const next = cardOf(result, titleFor(result.actionId), langRef.current);
          if (next) showCard(next);
        }
        return;
      }
      if (event.state === "running") {
        if (QUIET_SURFACES.has(event.surface) && !own.current.has(event.runId)) {
          titleFor(event.actionId);
          return;
        }
        const step = typeof event.step === "number" ? event.step : null;
        setRunning((now) => (now?.runId === event.runId ? { ...now, step } : { runId: event.runId, actionId: event.actionId, title: titleFor(event.actionId), step, surface: event.surface }));
        return;
      }
      if (own.current.has(event.runId)) return;
      setRunning((now) => (now?.runId === event.runId ? null : now));
      const result = event.result;
      if (!result) return;
      if (QUIET_SURFACES.has(event.surface) && !result.state.startsWith("needs-") && result.error?.code !== "turned-off") return;
      settle(result, event.surface);
    });
    return () => void off();
  }, [settle, showCard, titleFor]);

  const rerun = useCallback((extra: Partial<ActionRunParams>) => {
    if (!prompt) return;
    setPrompt(null);
    if (prompt.inputLost) {
      showCard(failure({ code: "input-lost", message: "" }, prompt.actionId, prompt.title));
      return;
    }
    void launch({ id: prompt.actionId, surface: prompt.surface, ...(prompt.input !== undefined ? { input: prompt.input } : {}), ...(prompt.params ? { params: prompt.params } : {}), ...extra });
  }, [launch, prompt, showCard]);

  const answerSecrets = useCallback((values: Record<string, string>) => {
    if (!prompt || prompt.kind !== "secrets") return;
    setSubmitting(true);
    setSecretFailed(false);
    void (async () => {
      try {
        for (const name of prompt.names) {
          const value = values[name]?.trim();
          if (value) await actions.setSecret({ id: prompt.actionId, name, value });
        }
        rerun({});
      } catch {
        setSecretFailed(true);
      } finally {
        setSubmitting(false);
      }
    })();
  }, [prompt, rerun]);

  const cancel = useCallback(() => {
    if (running) void actions.cancel({ runId: running.runId }).catch(() => undefined);
  }, [running]);

  const start = useCallback((id: string) => void launch({ id, surface: "island" }), [launch]);

  return useMemo(() => ({
    prompt,
    running,
    card,
    submitting,
    secretFailed,
    start,
    answerParams: (values) => rerun({ params: values }),
    answerSecrets,
    confirm: (always) => {
      if (prompt?.kind === "confirm") rerun({ confirmed: always ? "always" : true, content: prompt.confirm.content });
    },
    dismissPrompt: () => setPrompt(null),
    cancel,
    dismissCard,
    holdCard,
    releaseCard,
    openPage,
  }), [answerSecrets, cancel, card, dismissCard, holdCard, releaseCard, openPage, prompt, rerun, running, secretFailed, start, submitting]);
}

export function startFromElsewhere(id: string) {
  void actions.run({ id, surface: "island", runId: newRunId() }).catch((error: unknown) => console.error(`[actions] ${id} could not start`, error));
}
