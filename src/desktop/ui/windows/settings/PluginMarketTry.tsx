import { useEffect, useRef, useState } from "react";
import { AppWindow, LoaderCircle, X } from "lucide-react";
import { useErrorText, useTranslation } from "../../i18n";
import { useWindowLight } from "../../lib/theme/useWindowLight";
import { closePluginTryWindow, listenPluginTryWindowClosed, openPluginTryWindow } from "../plugin-try/api";
import { marketClient } from "./pluginMarketActions";

type TryState = { kind: "loading" } | { kind: "open"; label: string } | { kind: "none" } | { kind: "failed"; message: string };

export function PluginMarketTry({ name, title, onClose }: { name: string; title: string; onClose: () => void }) {
  const copy = useTranslation().settings.pluginHost.marketPage.detail.try;
  const errorText = useErrorText();
  const light = useWindowLight();
  const [theme] = useState<"dark" | "light">(light ? "light" : "dark");
  const closing = useRef(onClose);
  const [state, setState] = useState<TryState>({ kind: "loading" });
  const windowTitle = copy.frameTitle(title);

  useEffect(() => {
    let live = true;
    void marketClient
      .tryPackage({ name })
      .then(async (res) => {
        if (!live) return;
        if (!res) return setState({ kind: "none" });
        const label = await openPluginTryWindow(res.id, theme, windowTitle);
        if (live) setState({ kind: "open", label });
        else void closePluginTryWindow().catch(() => undefined);
      })
      .catch((failure: unknown) => live && setState({ kind: "failed", message: errorText(failure) }));
    return () => {
      live = false;
      void closePluginTryWindow().catch(() => undefined);
    };
  }, [errorText, name, theme, windowTitle]);

  useEffect(() => {
    closing.current = onClose;
  }, [onClose]);

  const openLabel = state.kind === "open" ? state.label : null;
  useEffect(() => {
    if (!openLabel) return;
    let stop: (() => void) | null = null;
    let live = true;
    void listenPluginTryWindowClosed((label) => {
      if (label === openLabel) closing.current();
    })
      .then((unlisten) => {
        if (live) stop = unlisten;
        else unlisten();
      })
      .catch((error: unknown) => console.error("Failed to listen for plugin try window close", error));
    return () => {
      live = false;
      stop?.();
    };
  }, [openLabel]);

  return (
    <section className="market-try" aria-label={copy.title} data-market-try={state.kind}>
      <div className="market-try__head">
        <span className="market-try__title">{copy.title}</span>
        <button className="plugin-icon-btn" type="button" aria-label={copy.close} title={copy.close} onClick={onClose}>
          <X size={14} strokeWidth={2.2} aria-hidden="true" />
        </button>
      </div>
      {state.kind === "loading" ? <div className="plugin-page__summary"><LoaderCircle className="plugin-spin" size={13} strokeWidth={2.2} aria-hidden="true" />{copy.loading}</div> : null}
      {state.kind === "open" ? <div className="plugin-page__summary"><AppWindow size={13} strokeWidth={2.2} aria-hidden="true" />{copy.opened}</div> : null}
      {state.kind === "none" ? <p className="plugin-callout">{copy.none}</p> : null}
      {state.kind === "failed" ? <p className="plugin-callout plugin-callout--bad" role="alert">{state.message}</p> : null}
    </section>
  );
}
