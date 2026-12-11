import type { ComputerSnapshot } from "../../core/connection.ts";
import { groupSessions } from "./sessionGroups.ts";

type Groupable = { sessionId: string; light: string; updatedAt: number };
export type ComputerGroup<T> = { computer: ComputerSnapshot; live: boolean; known: boolean; sessions: T[] };

const BUSY_BEFORE_OFFLINE = new Set(["working", "needs", "yourTurn"]);

export function orderComputers(computers: readonly ComputerSnapshot[]): ComputerSnapshot[] {
  const reachable = (item: ComputerSnapshot) => item.state === "online" || item.state === "connecting";
  return [...computers.filter(reachable), ...computers.filter((item) => !reachable(item))];
}

export function buildComputerGroups<T extends Groupable>(
  computers: readonly ComputerSnapshot[],
  sessionsOf: (id: string) => T[] | undefined,
  pendingOf: (id: string) => Map<string, number>,
): ComputerGroup<T>[] {
  return orderComputers(computers).map((computer) => {
    const sessions = sessionsOf(computer.id);
    const rows = sessions ? groupSessions(sessions, pendingOf(computer.id)).flatMap((section) => section.data) : [];
    return { computer, live: computer.state === "online", known: sessions !== undefined, sessions: rows };
  });
}

export function wasBusyBeforeOffline(light: string): boolean {
  return BUSY_BEFORE_OFFLINE.has(light);
}

export function onlineSummary(computers: readonly ComputerSnapshot[]): { online: number; total: number } {
  return { online: computers.filter((item) => item.state === "online").length, total: computers.length };
}
