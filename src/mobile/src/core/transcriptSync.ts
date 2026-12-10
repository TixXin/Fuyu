export type SyncMessage = { id: string; seq: number };
export type SyncTail<M extends SyncMessage> = { messages: M[]; nextCursor: string | null; hasMore: boolean };
export type SyncRef = { provider: string; sessionId: string };
export type TailRequest<M extends SyncMessage> = (params: SyncRef & { limit: number; cursor?: string }) => Promise<SyncTail<M>>;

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
