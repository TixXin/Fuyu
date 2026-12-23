import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { aiV1 } from "@fuyu/plugin-services";
import { windowServices } from "../../features/plugin-kernel/services";
import { failureOf, type AskFailure, type AskTurn } from "../../features/ask/conversation";
import { consentKeyFor, customHostOf, loadImageConsent, needsImageConsent, saveImageConsent, screenshotMessages, screenshotText, systemPrompt, type ScreenshotSource } from "../../features/screenshot/ask";
import { screenshotImage } from "../../features/screenshot/askImage";
import { findScreenshotWords } from "../../features/screenshot/api";
import type { Annotation } from "../../features/screenshot/annotations";
import type { PixelRect } from "../../features/screenshot/selection";
import { loadSettings, purposeEngineChoice } from "../../lib/ai-services/storage";

const ai = windowServices.get(aiV1);

export type AskStage =
  | { kind: "checking" }
  | { kind: "setup"; failure: AskFailure }
  | { kind: "consent"; engine: string; host: string | null }
  | { kind: "reading" }
  | { kind: "nothing" }
  | { kind: "unreadable"; error: unknown }
  | { kind: "ready"; source: ScreenshotSource };

type Status = { engine: string; local: boolean; images: boolean };

export function useScreenshotAsk(picture: RefObject<HTMLCanvasElement | null>, selection: PixelRect, items: readonly Annotation[]) {
  const [stage, setStage] = useState<AskStage>({ kind: "checking" });
  const [turns, setTurns] = useState<AskTurn[]>([]);
  const [local, setLocal] = useState<boolean | null>(null);
  const status = useRef<Status | null>(null);
  const run = useRef(0);
  const latest = useRef<AskTurn[]>([]);
  const running = useRef<AbortController | null>(null);
  const capture = useRef({ picture, selection, items });
  capture.current = { picture, selection, items };

  const readText = useCallback((id: number) => {
    setStage({ kind: "reading" });
    findScreenshotWords(capture.current.selection).then(
      (lines) => {
        if (id !== run.current) return;
        const text = screenshotText(Array.isArray(lines) ? lines : []);
        setStage(text ? { kind: "ready", source: { kind: "text", text } } : { kind: "nothing" });
      },
      (error: unknown) => { if (id === run.current) setStage({ kind: "unreadable", error }); },
    );
  }, []);

  const sendImage = useCallback((id: number) => {
    const { picture: canvas, selection: area, items: drawn } = capture.current;
    const image = canvas.current ? screenshotImage(canvas.current, area, drawn) : null;
    if (id !== run.current) return;
    if (image) setStage({ kind: "ready", source: { kind: "image", image } });
    else readText(id);
  }, [readText]);

  useEffect(() => {
    const id = ++run.current;
    const engine = purposeEngineChoice(loadSettings(), "vision");
    ai.status(engine ? { engine } : {}).then(
      (readiness) => {
        if (id !== run.current) return;
        if (!readiness.ready) {
          setStage({ kind: "setup", failure: { kind: "notConfigured" } });
          return;
        }
        status.current = readiness;
        setLocal(readiness.local);
        if (!readiness.images) {
          readText(id);
          return;
        }
        const baseUrl = loadSettings().customBaseUrl;
        const key = consentKeyFor(readiness.engine, baseUrl);
        if (needsImageConsent(readiness, key, loadImageConsent(localStorage))) {
          setStage({ kind: "consent", engine: readiness.engine, host: readiness.engine === "custom" ? customHostOf(baseUrl) || null : null });
        } else sendImage(id);
      },
      (error: unknown) => { if (id === run.current) setStage({ kind: "setup", failure: failureOf(error) }); },
    );
    return () => {
      run.current += 1;
      running.current?.abort();
    };
  }, [readText, sendImage]);

  const allowImage = useCallback(() => {
    const current = status.current;
    if (current) saveImageConsent(localStorage, consentKeyFor(current.engine, loadSettings().customBaseUrl));
    sendImage(run.current);
  }, [sendImage]);

  const textOnly = useCallback(() => readText(run.current), [readText]);

  const update = useCallback((turnId: number, change: (turn: AskTurn) => AskTurn) => {
    setTurns((list) => {
      const next = list.map((turn) => (turn.id === turnId ? change(turn) : turn));
      latest.current = next;
      return next;
    });
  }, []);

  const ask = useCallback((question: string): boolean => {
    if (stage.kind !== "ready" || !question || latest.current.some((turn) => turn.state === "asking")) return false;
    const source = stage.source;
    const kept = latest.current.filter((turn) => turn.state === "done");
    const turnId = Date.now();
    const next: AskTurn[] = [...kept, { id: turnId, question, answer: "", state: "asking", failure: null }];
    latest.current = next;
    setTurns(next);
    const messages = screenshotMessages(source, kept, question);
    const engine = purposeEngineChoice(loadSettings(), "vision");
    const controller = new AbortController();
    running.current = controller;
    ai.ask({ messages, system: systemPrompt(source), ...(engine ? { engine } : {}) }, { signal: controller.signal, onProgress: ({ piece }) => update(turnId, (turn) => ({ ...turn, answer: turn.answer + piece })) }).then(
      (answer) => {
        update(turnId, (turn) => ({ ...turn, answer: answer.text, state: "done" }));
        setLocal(answer.local);
      },
      (error: unknown) => update(turnId, (turn) => ({ ...turn, state: "failed", failure: failureOf(error) })),
    );
    return true;
  }, [stage, update]);

  const busy = turns.some((turn) => turn.state === "asking");
  return { stage, turns, local, busy, ask, allowImage, textOnly };
}
