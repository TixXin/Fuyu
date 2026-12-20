const keyOf = (desktopId: string, provider: string, sessionId: string) => `${desktopId}\u0000${provider}\u0000${sessionId}`;

function parseKey(key: string): { desktopId: string; provider: string; sessionId: string } | null {
  const parts = key.split("\u0000");
  if (parts.length !== 3) return null;
  return { desktopId: parts[0], provider: parts[1], sessionId: parts[2] };
}

export class LockStateTracker {
  private readonly locked = new Set<string>();
  private readonly sensitive = new Set<string>();

  isLocked(desktopId: string, provider: string, sessionId: string): boolean {
    return this.locked.has(keyOf(desktopId, provider, sessionId));
  }

  markSession(
    desktopId: string,
    provider: string,
    sessionId: string,
    locked: boolean,
    unlockSensitive = false,
  ): { changed: boolean; unlocked: boolean } {
    if (!desktopId || !provider || !sessionId) return { changed: false, unlocked: false };
    const key = keyOf(desktopId, provider, sessionId);
    if (unlockSensitive || locked) this.sensitive.add(key);
    const had = this.locked.has(key);
    if (locked) {
      this.locked.add(key);
      return { changed: !had, unlocked: false };
    }
    this.locked.delete(key);
    return { changed: had, unlocked: had };
  }

  markDesktop(desktopId: string, locked: boolean): { changed: boolean; unlocked: boolean } {
    if (!desktopId) return { changed: false, unlocked: false };
    const prefix = `${desktopId}\u0000`;
    if (!locked) {
      let changed = false;
      for (const key of [...this.locked]) {
        if (!key.startsWith(prefix)) continue;
        this.locked.delete(key);
        changed = true;
      }
      return { changed, unlocked: changed };
    }
    let changed = false;
    for (const key of this.sensitive) {
      if (!key.startsWith(prefix) || this.locked.has(key)) continue;
      this.locked.add(key);
      changed = true;
    }
    return { changed, unlocked: false };
  }

  lockedForDesktop(desktopId: string): { provider: string; sessionId: string }[] {
    const prefix = `${desktopId}\u0000`;
    const list: { provider: string; sessionId: string }[] = [];
    for (const key of this.locked) {
      if (!key.startsWith(prefix)) continue;
      const parsed = parseKey(key);
      if (parsed) list.push({ provider: parsed.provider, sessionId: parsed.sessionId });
    }
    return list;
  }

  dropDesktop(desktopId: string): boolean {
    const prefix = `${desktopId}\u0000`;
    let changed = false;
    for (const key of [...this.locked]) {
      if (!key.startsWith(prefix)) continue;
      this.locked.delete(key);
      changed = true;
    }
    for (const key of [...this.sensitive]) {
      if (key.startsWith(prefix)) this.sensitive.delete(key);
    }
    return changed;
  }
}
