import { Component, Suspense, createElement, useCallback, useSyncExternalStore } from "react";
import { DEFAULT_LOCALE, normalizeLocale } from "../locale.mjs";

function resolveLocaleSource(input) {
  if (!input || typeof input !== "object") return null;
  try {
    if ("locale" in input && input.locale && typeof input.locale === "object") return input.locale;
  } catch {
    return null;
  }
  return input;
}

export function usePluginLocale(input, fallback = DEFAULT_LOCALE) {
  const defaultLocale = normalizeLocale(fallback);
  const read = useCallback(() => {
    const source = resolveLocaleSource(input);
    if (!source) return defaultLocale;
    try {
      if (typeof source.current === "string") return normalizeLocale(source.current);
      if (typeof source.current === "function") return normalizeLocale(source.current());
    } catch {
      return defaultLocale;
    }
    return defaultLocale;
  }, [input, defaultLocale]);
  const subscribe = useCallback(
    (notify) => {
      const source = resolveLocaleSource(input);
      if (!source || typeof source.onChange !== "function") return () => {};
      const off = source.onChange(() => notify());
      return () => {
        if (typeof off === "function") void off();
      };
    },
    [input],
  );
  return useSyncExternalStore(subscribe, read, read);
}

export function useSlotItems(registry, name, group) {
  const subscribe = useCallback((notify) => registry.subscribe((changed) => changed === name && notify()), [registry, name]);
  const read = useCallback(() => registry.items(name, group), [registry, name, group]);
  return useSyncExternalStore(subscribe, read, read);
}

class ItemBoundary extends Component {
  constructor(props) {
    super(props);
    this.state = { error: null };
  }

  static getDerivedStateFromError(error) {
    return { error };
  }

  componentDidCatch(error) {
    const { slot, item, onError } = this.props;
    onError?.({ slot, id: item.id, owner: item.owner, external: item.external, error });
  }

  render() {
    if (this.state.error) return this.props.fallback ? this.props.fallback(this.state.error, this.props.item) : null;
    return this.props.children;
  }
}

export function SlotItems({ registry, name, group, props, propsFor, select, wrap, fallback, onError }) {
  const items = useSlotItems(registry, name, group);
  return (select ? select(items) : items).map((item) => {
    const itemProps = propsFor ? propsFor(item, props) : props;
    const node = createElement(Suspense, { fallback: null }, createElement(item.component, itemProps));
    return createElement(ItemBoundary, { key: `${item.owner}:${item.id}:${item.seq}`, slot: name, item, fallback, onError }, wrap ? wrap(item, node) : node);
  });
}

export function installShared(modules) {
  globalThis.__FUYU_SHARED__ = { ...globalThis.__FUYU_SHARED__, ...modules };
}
