const remembered = new Map<string, boolean>();

export function rememberDesktopAttachmentSupport(desktopId: string | null | undefined, supported: boolean): void {
  if (!desktopId) return;
  remembered.set(desktopId, supported);
}

export function getDesktopAttachmentSupport(desktopId: string | null | undefined): boolean | null {
  if (!desktopId) return null;
  return remembered.get(desktopId) ?? null;
}

export function dropDesktopAttachmentSupport(desktopId: string): void {
  remembered.delete(desktopId);
}
