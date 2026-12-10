export function formatMemoryBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 MB";
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) {
    return `${(mb / 1024).toFixed(mb >= 10 * 1024 ? 1 : 2)} GB`;
  }
  return `${Math.max(1, Math.round(mb))} MB`;
}
