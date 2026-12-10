export function normalizeTailParams(params: unknown): {
  provider: string;
  sessionId: string;
  limit: number | null;
  cursor: string | null;
};
export function normalizeSubscribeParams(params: unknown): {
  provider: string;
  sessionId: string;
  cursor: string | null;
};
export function normalizeUnsubscribeParams(params: unknown): {
  provider: string;
  sessionId: string;
};
export function provideTranscriptService(ctx: unknown): void;
