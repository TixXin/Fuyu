import { useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useLocale, useTranslation } from "../../i18n";
import { useWindowLight } from "../../lib/theme/useWindowLight";
import { useWindowSkin } from "../../lib/theme/useWindowSkin";
import type { TryTheme } from "./api";
import { readTryQuery, tryFrameHeight, tryPageUrl } from "./tryPage";
import "./PluginTryWindow.css";

export function PluginTryWindow() {
  const copy = useTranslation().settings.pluginHost.marketPage.detail.try;
  const { locale } = useLocale();
  const light = useWindowLight();
  useWindowSkin();
  const query = useMemo(() => readTryQuery(window.location.search), []);
  const frame = useRef<HTMLIFrameElement>(null);
  const [theme, setTheme] = useState<TryTheme>(query.theme);
  const [height, setHeight] = useState<number | null>(null);

  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      if (event.source !== frame.current?.contentWindow || event.origin !== "null") return;
      const size = tryFrameHeight(event.data);
      if (size !== null) setHeight(size);
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      void getCurrentWindow().close().catch(() => undefined);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <main className={`plugin-try${light ? " island-light" : ""}`} data-plugin-try={query.id ? "ready" : "none"}>
      <header className="plugin-try__head">
        <span className="plugin-try__title" title={query.title}>{copy.title}</span>
        <div className="plugin-try__controls">
          {(["dark", "light"] as const).map((value) => (
            <button key={value} type="button" className="plugin-try__theme" aria-pressed={theme === value} data-try-theme={value} onClick={() => setTheme(value)}>
              {copy.theme[value]}
            </button>
          ))}
        </div>
      </header>
      <div className="plugin-try__stage">
        {query.id ? (
          <iframe
            ref={frame}
            key={`${theme}-${locale}`}
            className="plugin-try__frame"
            title={query.title || copy.title}
            sandbox="allow-scripts"
            referrerPolicy="no-referrer"
            src={tryPageUrl(query.id, theme, locale)}
            style={height === null ? undefined : { height }}
          />
        ) : (
          <p className="plugin-try__empty">{copy.none}</p>
        )}
      </div>
      <p className="plugin-try__note">{copy.note}</p>
    </main>
  );
}
