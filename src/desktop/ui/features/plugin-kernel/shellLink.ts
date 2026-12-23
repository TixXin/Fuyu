export interface ShellLink {
  open: boolean;
  states: Readonly<Record<string, string>>;
}

let link: ShellLink = { open: false, states: {} };
const listeners = new Set<() => void>();

export function setShellOpen(open: boolean) {
  if (link.open === open) return;
  link = { open, states: open ? link.states : {} };
  for (const listener of [...listeners]) listener();
}

export function setShellPlugins(plugins: readonly { id?: unknown; state?: unknown }[]) {
  const states: Record<string, string> = {};
  for (const { id, state } of plugins) if (typeof id === "string" && typeof state === "string") states[id] = state;
  if (JSON.stringify(states) === JSON.stringify(link.states)) return;
  link = { ...link, states };
  for (const listener of [...listeners]) listener();
}

export function shellLink(): ShellLink {
  return link;
}

export function subscribeShellLink(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function waitsForPlugin({ open, states }: ShellLink, plugin: string): boolean {
  return !open || states[plugin] !== "running";
}
