export const DEFAULT_LOCALE = "zh-CN";

export function normalizeLocale(value) {
  if (typeof value === "string" && value.trim().toLowerCase().startsWith("en")) return "en";
  return DEFAULT_LOCALE;
}

const clean = (value) => (typeof value === "string" && value.trim() !== "" ? value.trim() : null);

export function pickLocale(map, locale = DEFAULT_LOCALE) {
  if (typeof map === "string") return clean(map) ?? "";
  if (map === null || typeof map !== "object" || Array.isArray(map)) return "";
  const raw = typeof locale === "string" && locale.trim() !== "" ? locale.trim() : DEFAULT_LOCALE;
  const current = normalizeLocale(raw);
  const language = raw.split("-")[0];
  const preferred = [raw, current, language, current === "en" ? "zh-CN" : "en", "zh-CN", "en"];
  for (const key of preferred) {
    const text = clean(map[key]);
    if (text) return text;
  }
  for (const value of Object.values(map)) {
    const text = clean(value);
    if (text) return text;
  }
  return "";
}

export function createLocaleStore(initial = DEFAULT_LOCALE) {
  let current = normalizeLocale(initial);
  const listeners = new Set();
  return {
    current: () => current,
    set(next) {
      const normalized = normalizeLocale(next);
      if (normalized === current) return false;
      current = normalized;
      for (const listener of [...listeners]) {
        try {
          listener(current);
        } catch (error) {
          queueMicrotask(() => {
            throw error;
          });
        }
      }
      return true;
    },
    onChange(listener) {
      if (typeof listener !== "function") throw new TypeError("ctx.locale.onChange requires a listener function");
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    pick: (map) => pickLocale(map, current),
  };
}

export function bindDocumentLocale(store, options = {}) {
  const doc = options.document ?? (typeof document !== "undefined" ? document : null);
  const win = options.window ?? (typeof window !== "undefined" ? window : null);
  const storageKey = options.storageKey ?? "fuyu-locale";
  const Observer = options.MutationObserver ?? (typeof MutationObserver !== "undefined" ? MutationObserver : null);

  const syncFromStorage = () => {
    try {
      const saved = win?.localStorage?.getItem(storageKey);
      if (typeof saved === "string" && saved.trim() !== "") store.set(saved);
    } catch {
      return;
    }
  };

  const syncFromLang = () => {
    const lang = doc?.documentElement?.lang;
    if (typeof lang === "string" && lang.trim() !== "") store.set(lang);
  };

  syncFromLang();
  syncFromStorage();

  let observer = null;
  if (Observer && doc?.documentElement) {
    observer = new Observer(syncFromLang);
    observer.observe(doc.documentElement, { attributes: true, attributeFilter: ["lang"] });
  }

  const onStorage = (event) => {
    if (!event || event.key === storageKey || event.key === null) syncFromStorage();
  };
  win?.addEventListener?.("storage", onStorage);

  return () => {
    observer?.disconnect?.();
    win?.removeEventListener?.("storage", onStorage);
  };
}

export function createPluginLocaleClient(initialCtx = null, fallback = DEFAULT_LOCALE) {
  const defaultLocale = normalizeLocale(fallback);
  let source = null;
  let unsubscribeSource = null;
  const listeners = new Set();

  const read = () => {
    try {
      if (source && typeof source.current === "string") return normalizeLocale(source.current);
      if (source && typeof source.current === "function") return normalizeLocale(source.current());
    } catch {
      return defaultLocale;
    }
    return defaultLocale;
  };

  const notify = () => {
    const next = read();
    for (const listener of [...listeners]) {
      try {
        listener(next);
      } catch (error) {
        queueMicrotask(() => {
          throw error;
        });
      }
    }
  };

  const bind = (ctx) => {
    const before = read();
    if (unsubscribeSource) {
      const stop = unsubscribeSource;
      unsubscribeSource = null;
      void stop();
    }
    let next = null;
    try {
      next = ctx && typeof ctx === "object" && "locale" in ctx ? ctx.locale : ctx;
    } catch {
      next = null;
    }
    if (!next || typeof next.onChange !== "function") {
      source = null;
      if (read() !== before) notify();
      return () => {};
    }
    source = next;
    unsubscribeSource = next.onChange(() => notify());
    if (read() !== before) notify();
    return () => {
      if (source === next) {
        source = null;
        if (unsubscribeSource) {
          const stop = unsubscribeSource;
          unsubscribeSource = null;
          void stop();
        }
      }
    };
  };

  if (initialCtx) bind(initialCtx);

  return {
    current: read,
    pick: (map) => pickLocale(map, read()),
    onChange(listener) {
      if (typeof listener !== "function") throw new TypeError("onChange requires a listener function");
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    bind,
  };
}
