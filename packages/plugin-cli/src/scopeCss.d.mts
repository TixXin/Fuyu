export type ScopeFinding = { kind: "document" | "host"; selector: string };

export function scopeHashOf(plugin: string): string;
export function scopeSelectorOf(plugin: string): string;
export function splitTopLevel(text: string, separator: string): string[];
export function scopeCss(css: string, plugin: string): { css: string; found: ScopeFinding[] };
