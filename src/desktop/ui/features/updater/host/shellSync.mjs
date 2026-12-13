const NON_REGISTRY_TOKENS = new Set(["*", "directory", "folder"]);
const SYNC_DELAY_MS = 1500;

export function registeredExtensionsOf(items) {
  const extensions = new Set();
  for (const item of items ?? []) {
    if (!item?.active) continue;
    for (const handler of item.fileHandlers ?? []) {
      for (const ext of handler?.extensions ?? []) {
        if (typeof ext !== "string") continue;
        const clean = ext.toLowerCase();
        if (clean && !NON_REGISTRY_TOKENS.has(clean)) extensions.add(clean);
      }
    }
  }
  return [...extensions].sort();
}

export function startShellIntegrationSync(ctx, commands) {
  if (typeof ctx?.rust?.call !== "function" || !commands) return () => undefined;
  let stopTimer = null;
  let lastKey = null;

  const pushNow = async () => {
    let items;
    try {
      const answer = await commands.list();
      items = Array.isArray(answer?.items) ? answer.items : [];
    } catch {
      return;
    }
    const extensions = registeredExtensionsOf(items);
    const key = extensions.join(",");
    if (key === lastKey) return;
    lastKey = key;
    await ctx.rust.call("shellIntegration.sync", { extensions }).catch(() => {
      lastKey = null;
    });
  };

  const schedule = () => {
    if (stopTimer) {
      const cancel = stopTimer;
      stopTimer = null;
      void cancel();
    }
    if (typeof ctx.setTimeout === "function") {
      stopTimer = ctx.setTimeout(() => {
        stopTimer = null;
        void pushNow();
      }, SYNC_DELAY_MS);
    } else {
      void pushNow();
    }
  };

  schedule();
  const offChanged = typeof commands.on === "function" ? commands.on("changed", schedule) : () => undefined;
  const stop = () => {
    if (stopTimer) {
      const cancel = stopTimer;
      stopTimer = null;
      void cancel();
    }
    void offChanged?.();
  };
  if (typeof ctx.effect === "function") ctx.effect(() => stop, "updater.shellIntegration.sync");
  return stop;
}
