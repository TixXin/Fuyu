import type { Context } from "@fuyu/plugin-base";
import type { ClipboardCaptured, ClipboardChanged, ClipboardImage, ClipboardTexts, ServiceErrorCode } from "@fuyu/plugin-services";

export const name: "clipboard";
export const MAX_LIMIT: number;
export const MAX_IMAGE_BYTES: number;
export function fromRust(error: unknown): Error & { code: ServiceErrorCode; data: { reason: string; args?: Record<string, unknown>; detail?: string } };
export function limitOf(params: unknown): number | undefined;
export function imagesOf(params: unknown): boolean;
export function includeRichOf(params: unknown): boolean;
export function imageParamsOf(params: unknown): { id: string; size: "thumb" | "original"; maxBytes: number };
export function serviceImage(answer: unknown): ClipboardImage;
export function copyParamsOf(params: unknown): { text: string };
export function pasteParamsOf(params: unknown): { text: string; enter: boolean };
export function serviceTexts(answer: unknown): ClipboardTexts;
export function capturedOf(message: unknown): ClipboardCaptured | null;
export function changedOf(message: unknown): ClipboardChanged | null;
export function apply(ctx: Context): void;
