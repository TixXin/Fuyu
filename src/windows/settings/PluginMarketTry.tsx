import { useEffect, useRef, useState } from "react";
import { LoaderCircle, X } from "lucide-react";
import { useErrorText, useLocale, useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform.ts";
import { marketClient } from "./pluginMarketActions";

const TRY_BASE = `${isMacOS ? "fuyu-plugin://localhost" : "http://fuyu-plugin.localhost"}/try`;
const MIN_HEIGHT = 120;
const MAX_HEIGHT = 1200;

type TryState = { kind: "loading" } | { kind: "ready"; id: string } | { kind: "none" } | { kind: "failed"; message: string };

export function tryPageUrl(id: string, theme: "dark" | "light", locale: string): string {
  return `${TRY_BASE}/${id}/index.html#${new URLSearchParams({ theme, locale: locale === "en" ? "en" : "zh-CN" }).toString()}`;
}

export function PluginMarketTry({ name, title, onClose }: { name: string; title: string; onClose: () => void }) {
  const { locale } = useLocale();
  const copy = useTranslation().settings.pluginHost.marketPage.detail.try;
  const errorText = useErrorText();
  const frame = useRef<HTMLIFrameElement>(null);
  const [state, setState] = useState<TryState>({ kind: "loading" });
  const [theme, setTheme] = useState<"dark" | "light">("dark");
  const [height, setHeight] = useState(320);

  useEffect(() => {
    let live = true;
    void marketClient
      .tryPackage({ name })
      .then((res) => live && setState(res ? { kind: "ready", id: res.id } : { kind: "none" }))
      .catch((failure: unknown) => live && setState({ kind: "failed", message: errorText(failure) }));
    return () => {
      live = false;
    };
  }, [errorText, name]);

  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      if (event.source !== frame.current?.contentWindow || event.origin !== "null") return;
      const size: unknown = (event.data as { fuyuTry?: { height?: unknown } } | null)?.fuyuTry?.height;
      if (typeof size === "number" && Number.isFinite(size)) setHeight(Math.min(Math.max(Math.round(size), MIN_HEIGHT), MAX_HEIGHT));
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, []);

  return (
    <section className="market-try" aria-label={copy.title} data-market-try={state.kind}>
      <div className="market-try__head">
        <span className="market-try__title">{copy.title}</span>
        <div className="market-try__controls">
          {(["dark", "light"] as const).map((value) => (
            <button key={value} type="button" className="plugin-btn plugin-btn--ghost plugin-btn--sm" aria-pressed={theme === value} data-try-theme={value} onClick={() => setTheme(value)}>
              {copy.theme[value]}
            </button>
          ))}
          <button className="plugin-icon-btn" type="button" aria-label={copy.close} title={copy.close} onClick={onClose}>
            <X size={14} strokeWidth={2.2} aria-hidden="true" />
          </button>
        </div>
      </div>
      {state.kind === "loading" ? <div className="plugin-page__summary"><LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" />{copy.loading}</div> : null}
      {state.kind === "none" ? <p className="plugin-callout">{copy.none}</p> : null}
      {state.kind === "failed" ? <p className="plugin-callout plugin-callout--bad" role="alert">{state.message}</p> : null}
      {state.kind === "ready" ? (
        <iframe
          ref={frame}
          key={`${state.id}-${theme}-${locale}`}
          className="market-try__frame"
          title={copy.frameTitle(title)}
          sandbox="allow-scripts"
          referrerPolicy="no-referrer"
          src={tryPageUrl(state.id, theme, locale)}
          style={{ height }}
        />
      ) : null}
      <p className="market-try__note">{copy.note}</p>
    </section>
  );
}
