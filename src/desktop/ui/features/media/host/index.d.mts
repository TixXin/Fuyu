import type { Context } from "@fuyu/plugin-base";
import type { MediaSessions, NowPlaying, ServiceErrorCode } from "@fuyu/plugin-services";

export const name: "music";
export function fromRust(error: unknown): Error & { code: ServiceErrorCode; data: { reason: string; args?: Record<string, unknown>; detail?: string } };
export function serviceNowPlaying(state: unknown, options?: { includeCover?: boolean }): NowPlaying;
export function serviceSessions(answer: unknown): MediaSessions;
export function nowPlayingParamsOf(params: unknown): { sessionId?: string; includeCover?: boolean };
export function sessionParamsOf(params: unknown, method?: string): { sessionId?: string };
export function positionOf(params: unknown): number;
export function seekParamsOf(params: unknown): { positionMs: number; sessionId?: string };
export function apply(ctx: Context): void;
