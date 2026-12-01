import { useCallback, useEffect, useRef, useState } from "react";
import { aiV1, type AiStatus } from "@fuyu/plugin-services";
import { windowServices } from "../plugin-kernel/services";
import { failureOf, messagesFor, questionOf, type AskFailure, type AskTurn } from "./conversation.ts";

const ai = windowServices.get(aiV1);

export type AskReadiness = AiStatus | { failure: AskFailure } | null;

export function useAskConversation(active: boolean) {
  const [turns, setTurns] = useState<AskTurn[]>([]);
  const [trimmed, setTrimmed] = useState(false);
  const [readiness, setReadiness] = useState<AskReadiness>(null);
  const latest = useRef<AskTurn[]>([]);
  const request = useRef(0);

  useEffect(() => {
    latest.current = turns;
  }, [turns]);

  const update = useCallback((id: number, change: (turn: AskTurn) => AskTurn) => {
    if (id !== request.current) return;
    setTurns((list) => list.map((turn) => (turn.id === id ? change(turn) : turn)));
  }, []);

  const check = useCallback(() => {
    const asked = request.current;
    ai.status({}).then(
      (status) => { if (asked === request.current) setReadiness(status); },
      (error: unknown) => { if (asked === request.current) setReadiness({ failure: failureOf(error) }); },
    );
  }, []);

  const reset = useCallback(() => {
    request.current += 1;
    latest.current = [];
    setTurns([]);
    setTrimmed(false);
    setReadiness(null);
  }, []);

  useEffect(() => {
    if (active) check();
    else reset();
  }, [active, check, reset]);

  const ask = useCallback((text: string): boolean => {
    const question = questionOf(text);
    if (!question || latest.current.some((turn) => turn.state === "asking")) return false;
    const id = ++request.current;
    const { messages, trimmed: cut } = messagesFor(latest.current, question);
    const next: AskTurn[] = [...latest.current.filter((turn) => turn.state !== "failed"), { id, question, answer: "", state: "asking", failure: null }];
    latest.current = next;
    setTurns(next);
    setTrimmed(cut);
    ai.ask({ messages }, { onProgress: ({ piece }) => update(id, (turn) => ({ ...turn, answer: turn.answer + piece })) }).then(
      (answer) => {
        update(id, (turn) => ({ ...turn, answer: answer.text, state: "done" }));
        if (id === request.current) setReadiness((current) => ({ engine: answer.engine, ready: true, local: answer.local, images: current !== null && "images" in current && current.images }));
      },
      (error: unknown) => {
        const failure = failureOf(error);
        update(id, (turn) => ({ ...turn, state: "failed", failure }));
        if (id === request.current && failure.kind !== "failed") setReadiness({ failure });
      },
    );
    return true;
  }, [update]);

  const busy = turns.some((turn) => turn.state === "asking");
  return { turns, trimmed, readiness, busy, ask, reset, check };
}
