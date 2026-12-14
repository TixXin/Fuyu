export type SyncMessage = { id: string; seq: number };
export type SyncTail<M extends SyncMessage> = { messages: M[]; nextCursor: string | null; hasMore: boolean };
export type SyncRef = { provider: string; sessionId: string };
export type TailRequest<M extends SyncMessage> = (params: SyncRef & { limit: number; cursor?: string; before?: string }) => Promise<SyncTail<M>>;

export const FIRST_PAGE = 80;
export const PAGE_LIMIT = 200;
const MAX_PAGES = 10;

export function mergeMessages<M extends SyncMessage>(current: M[] | null, incoming: M[]): M[] {
  const byId = new Map((current ?? []).map((message) => [message.id, message]));
  for (const message of incoming) byId.set(message.id, message);
  return [...byId.values()].sort((a, b) => a.seq - b.seq);
}

export function lastSeq(messages: SyncMessage[] | null): number | null {
  if (!messages || messages.length === 0) return null;
  return messages.reduce((max, message) => Math.max(max, message.seq), messages[0].seq);
}

export type CatchUp<M extends SyncMessage> = { messages: M[]; cursor: string | null; hasMore: boolean; complete: boolean };

export async function catchUp<M extends SyncMessage>(request: TailRequest<M>, ref: SyncRef, after: number | null, limit = FIRST_PAGE): Promise<CatchUp<M>> {
  if (after === null) {
    const tail = await request({ ...ref, limit });
    return { messages: tail.messages, cursor: tail.nextCursor, hasMore: tail.hasMore, complete: true };
  }
  const collected: M[] = [];
  let cursor = String(after);
  for (let page = 0; page < MAX_PAGES; page += 1) {
    const tail = await request({ ...ref, limit: PAGE_LIMIT, cursor });
    collected.push(...tail.messages);
    cursor = tail.nextCursor ?? cursor;
    if (!tail.hasMore) return { messages: collected, cursor, hasMore: false, complete: true };
  }
  return { messages: collected, cursor, hasMore: false, complete: false };
}

export function oldestSeq(messages: SyncMessage[] | null): number | null {
  if (!messages || messages.length === 0) return null;
  return messages.reduce((min, message) => Math.min(min, message.seq), messages[0].seq);
}

export function supportsEarlierPaging(about: { features?: unknown } | null | undefined): boolean {
  return Array.isArray(about?.features) && about.features.includes("transcript.before");
}

export type EarlierPage<M extends SyncMessage> = { messages: M[]; hasMore: boolean };

export async function fetchEarlier<M extends SyncMessage>(request: TailRequest<M>, ref: SyncRef, current: SyncMessage[] | null, limit = PAGE_LIMIT): Promise<EarlierPage<M>> {
  const oldest = oldestSeq(current);
  if (oldest === null || oldest <= 1) return { messages: [], hasMore: false };
  const tail = await request({ ...ref, limit, before: String(oldest) });
  const older = tail.messages.filter((message) => message.seq < oldest);
  return { messages: older, hasMore: older.length > 0 && tail.hasMore };
}
