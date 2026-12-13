import type { ServiceErrorCode } from "@fuyu/plugin-services";

export const METHODS: Readonly<{ list: "todos.list"; days: "todos.days"; add: "todos.add"; update: "todos.update"; remove: "todos.remove"; note: "note.get"; setNote: "note.set" }>;
export function paramsOf(params: unknown): Record<string, unknown>;
export function fromRust(error: unknown): Error & { code: ServiceErrorCode | "not-found" | "unavailable"; data: { reason: string } };
export function fromAnswer(method: string, answer: unknown): unknown;
