export function changeAnnouncement(previous: string | null, next: string | null): string | null {
  const text = next?.trim() ?? "";
  if (!text || text === previous) return null;
  return text;
}
