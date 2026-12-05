export const MAX_OCR_TITLE_CHARS: 80;
export const MAX_TODO_NOTE_CHARS: 1000;
export const SHORT_SENDER_LINE_CHARS: 14;

export function noteImagePaths(text: string | null | undefined): string[];
export function formatNoteImage(path: string, label?: string): string;
export function stripNoteImages(text: string | null | undefined): string;
export function composeTodoNote(text: string | null | undefined, imagePaths: readonly string[], label?: string): string;
export function extractOcrTodoFields(rawText: string | null | undefined): { title: string; note: string };
