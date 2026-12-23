import { useCallback, useEffect, useRef, useState } from "react";
import { aiV1, type AiStatus } from "@fuyu/plugin-services";
import { windowServices } from "../plugin-kernel/services";
import {
  enqueueQuestion,
  failureOf,
  isTooLong,
  messagesFor,
  questionOf,
  removeQueuedQuestion,
  shiftQueuedQuestion,
  truncateForEdit,
  updateQueuedQuestion,
  type AskFailure,
  type AskTurn,
  type QueuedQuestion,
} from "./conversation.ts";

const ai = windowServices.get(aiV1);

export type AskReadiness = AiStatus | { failure: AskFailure } | null;
export type AskSubmitResult = "sent" | "queued" | "full" | "long" | null;

export function useAskConversation(active: boolean) {
  const [turns, setTurns] = useState<AskTurn[]>([]);
  const [queue, setQueue] = useState<QueuedQuestion[]>([]);
  const [trimmed, setTrimmed] = useState(false);
  const [readiness, setReadiness] = useState<AskReadiness>(null);
  const latest = useRef<AskTurn[]>([]);
  const queueRef = useRef<QueuedQuestion[]>([]);
  const request = useRef(0);
  const queueSeq = useRef(0);
  const editing = useRef<number | null>(null);
  const held = useRef(false);
  const running = useRef<AbortController | null>(null);

  const commitTurns = useCallback((next: AskTurn[]) => {
    latest.current = next;
    setTurns(next);
  }, []);

  const commitQueue = useCallback((next: QueuedQuestion[]) => {
    queueRef.current = next;
    setQueue(next);
  }, []);

  const update = useCallback((id: number, change: (turn: AskTurn) => AskTurn) => {
    if (id !== request.current) return;
    const next = latest.current.map((turn) => (turn.id === id ? change(turn) : turn));
    commitTurns(next);
  }, [commitTurns]);

  const check = useCallback(() => {
    const asked = request.current;
    ai.status({}).then(
      (status) => { if (asked === request.current) setReadiness(status); },
      (error: unknown) => { if (asked === request.current) setReadiness({ failure: failureOf(error) }); },
    );
  }, []);

  const reset = useCallback(() => {
    request.current += 1;
    running.current?.abort();
    commitTurns([]);
    commitQueue([]);
    editing.current = null;
    held.current = false;
    setTrimmed(false);
    setReadiness(null);
  }, [commitQueue, commitTurns]);

  const restart = useCallback(() => {
    reset();
    check();
  }, [check, reset]);

  useEffect(() => {
    if (active) check();
    else reset();
  }, [active, check, reset]);

  useEffect(() => () => running.current?.abort(), []);

  const startAsk = useCallback((question: string, baseTurns: readonly AskTurn[]) => {
    const id = ++request.current;
    running.current?.abort();
    const controller = new AbortController();
    running.current = controller;
    held.current = false;
    const { messages, trimmed: cut } = messagesFor(baseTurns, question);
    const next: AskTurn[] = [...baseTurns.filter((turn) => turn.state !== "failed" || turn.answer.trim()), { id, question, answer: "", state: "asking", failure: null }];
    commitTurns(next);
    setTrimmed(cut);
    ai.ask({ messages }, { signal: controller.signal, onProgress: ({ piece }) => update(id, (turn) => ({ ...turn, answer: turn.answer + piece })) }).then(
      (answer) => {
        if (id !== request.current) return;
        const finished = latest.current.map((turn) => (turn.id === id ? { ...turn, answer: answer.text, state: "done" as const } : turn));
        commitTurns(finished);
        setReadiness((current) => ({ engine: answer.engine, ready: true, local: answer.local, images: current !== null && "images" in current && current.images }));
        const { next: queued, rest } = shiftQueuedQuestion(queueRef.current, editing.current);
        held.current = queued === null && rest.length > 0;
        if (queued) {
          commitQueue(rest);
          startAsk(queued.text, finished);
        }
      },
      (error: unknown) => {
        if (id !== request.current) return;
        const failure = failureOf(error);
        update(id, (turn) => ({ ...turn, state: "failed", failure }));
        if (failure.kind !== "failed") setReadiness({ failure });
      },
    );
  }, [commitQueue, commitTurns, update]);

  const ask = useCallback((text: string): AskSubmitResult => {
    const question = questionOf(text);
    if (!question) return null;
    if (isTooLong(question)) return "long";
    if (latest.current.some((turn) => turn.state === "asking")) {
      const { queue: nextQueue, added } = enqueueQuestion(queueRef.current, question, ++queueSeq.current);
      if (!added) return "full";
      commitQueue(nextQueue);
      return "queued";
    }
    startAsk(question, latest.current);
    return "sent";
  }, [commitQueue, startAsk]);

  const editTurn = useCallback((turnId: number, text: string): boolean => {
    const question = questionOf(text);
    if (!question || !latest.current.some((turn) => turn.id === turnId)) return false;
    const base = truncateForEdit(latest.current, turnId);
    startAsk(question, base);
    return true;
  }, [startAsk]);

  const updateQueued = useCallback((id: number, text: string) => {
    commitQueue(updateQueuedQuestion(queueRef.current, id, text));
  }, [commitQueue]);

  const editQueued = useCallback((id: number | null) => {
    editing.current = id;
    if (!held.current) return;
    const { next, rest } = shiftQueuedQuestion(queueRef.current, id);
    held.current = next === null && rest.length > 0;
    if (!next) return;
    commitQueue(rest);
    startAsk(next.text, latest.current);
  }, [commitQueue, startAsk]);

  const removeQueued = useCallback((id: number) => {
    commitQueue(removeQueuedQuestion(queueRef.current, id));
  }, [commitQueue]);

  const sendQueued = useCallback((id: number): boolean => {
    if (latest.current.some((turn) => turn.state === "asking")) return false;
    const item = queueRef.current.find((entry) => entry.id === id);
    if (!item) return false;
    commitQueue(removeQueuedQuestion(queueRef.current, id));
    startAsk(item.text, latest.current);
    return true;
  }, [commitQueue, startAsk]);

  const busy = turns.some((turn) => turn.state === "asking");
  return { turns, queue, trimmed, readiness, busy, ask, editTurn, updateQueued, editQueued, removeQueued, sendQueued, restart };
}
