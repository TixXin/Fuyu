import type { Context } from "@fuyu/plugin-base";
import { useEffect, useId, useRef, useState, useSyncExternalStore } from "react";
import { ArrowIcon, StockIcon } from "./icons.tsx";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import {
  METHODS,
  displayCode,
  formatPercent,
  formatPrice,
  trendOf,
  type ColorScheme,
  type StockSettings,
} from "./model.ts";
import { PAGE_TITLE, text } from "./text.ts";
import { useStocks } from "./useStocks.ts";
import { SplitView, TilesView, type ViewProps } from "./views.tsx";
import { CardsView, DualView, TableView } from "./viewsMore.tsx";
import { StockWidget } from "./widget.tsx";
import "./styles.css";

const PAGE_ID = "@fuyu/stock";

type SettingsOpener = { settings?: { open?: () => unknown } };
type IslandOpener = { island?: { open?: (page?: string) => unknown } };

function settingsOpener(ctx: Context): (() => void) | null {
  const holder = (ctx as unknown as SettingsOpener).settings;
  const open = holder?.open;
  return typeof open === "function" ? () => void open.call(holder) : null;
}

function islandOpener(ctx: Context): (() => void) | null {
  const holder = (ctx as unknown as IslandOpener).island;
  const open = holder?.open;
  return typeof open === "function" ? () => void open.call(holder, PAGE_ID) : null;
}

function schemeClass(scheme: ColorScheme): string {
  return scheme === "greenUp" ? " is-green-up" : "";
}

export default function apply(ctx: Context) {
  bindLocale(ctx);
  const openSettings = settingsOpener(ctx);
  const openPage = islandOpener(ctx);

  function StockPage() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state, ready, error, invoke } = useStocks(ctx);
    const [selectedId, setSelectedId] = useState<string>("");
    const gradId = useId();
    const opened = useRef(false);
    const { settings } = state;

    const activeStock = settings.stocks.find((item) => item.id === selectedId) ?? settings.stocks[0] ?? null;

    useEffect(() => {
      if (!ready || opened.current) return;
      opened.current = true;
      if (settings.refreshOnOpen && settings.stocks.length > 0) invoke(METHODS.refresh, { soft: true });
    }, [ready, settings.refreshOnOpen, settings.stocks.length, invoke]);

    const activeId = activeStock?.id ?? "";
    const trendMissing = ready && activeId !== "" && !state.trends?.[activeId];
    useEffect(() => {
      if (trendMissing) invoke(METHODS.getTrend, { id: activeId });
    }, [trendMissing, activeId, state.updatedAt, invoke]);

    if (!ready) return <div className="fuyu-stock" />;

    if (settings.stocks.length === 0 || !activeStock) {
      return (
        <div className="fuyu-stock">
          <div className="fuyu-stock__empty">
            <span className="fuyu-stock__empty-icon" aria-hidden="true">
              <StockIcon size={20} />
            </span>
            <p className="fuyu-stock__note">{openSettings ? text.noStocks : `${text.noStocks} ${text.noStocksHint}`}</p>
            <div className="fuyu-stock__empty-actions">
              {openSettings && (
                <button type="button" className="fuyu-stock__go" onClick={() => void openSettings()}>
                  {text.goSettings}
                </button>
              )}
              <button type="button" className="fuyu-stock__secondary" onClick={() => invoke(METHODS.restoreSample)}>
                {text.loadSample}
              </button>
            </div>
          </div>
        </div>
      );
    }

    const viewProps: ViewProps = {
      state,
      activeStock,
      now: Date.now(),
      gradId,
      onSelect: setSelectedId,
      onRefresh: () => invoke(METHODS.refresh),
      onChangeView: (patch: Partial<Pick<StockSettings, "layout" | "colorScheme">>) => invoke(METHODS.setSettings, patch),
      onOpenSettings: openSettings,
    };

    const renderView = () => {
      switch (settings.layout) {
        case "tiles":
          return <TilesView {...viewProps} />;
        case "dual":
          return <DualView {...viewProps} />;
        case "table":
          return <TableView {...viewProps} />;
        case "cards":
          return <CardsView {...viewProps} />;
        default:
          return <SplitView {...viewProps} />;
      }
    };

    return (
      <div className={`fuyu-stock${schemeClass(settings.colorScheme)}`}>
        {renderView()}
        {error && <p className="fuyu-stock__note">{error}</p>}
      </div>
    );
  }

  function StockCollapsed() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state } = useStocks(ctx);
    const { settings } = state;
    const [index, setIndex] = useState(0);
    const count = settings.stocks.length;
    const rotate = settings.showInBar && settings.barMode === "rotate" && count > 1;

    useEffect(() => {
      if (!rotate) return;
      // eslint-disable-next-line fuyu/no-unmanaged-timer -- window part has no ctx timers; the effect cleanup clears it
      const timer = setTimeout(() => setIndex((value) => (value + 1) % count), settings.barSeconds * 1000);
      return () => clearTimeout(timer);
    }, [rotate, count, index, settings.barSeconds]);

    if (!settings.showInBar || count === 0) return null;
    const stock = settings.stocks[rotate ? index % count : 0];
    const quote = state.quotes[stock.id];
    const trend = trendOf(quote);
    return (
      <span className={`fuyu-stock-chip is-${trend}${schemeClass(settings.colorScheme)}`} title={`${stock.name} ${displayCode(stock)}`}>
        <span className="fuyu-stock-chip__name">{stock.name}</span>
        {settings.barPrice && quote && quote.price !== null && <span className="fuyu-stock-chip__price">{formatPrice(quote.price)}</span>}
        {(trend === "up" || trend === "down") && <ArrowIcon direction={trend} size={11} />}
        <span className="fuyu-stock-chip__pct">{quote && quote.price !== null ? formatPercent(quote.percent) : "--"}</span>
      </span>
    );
  }

  function StockWidgetSlot({ width, height }: { width: number; height: number }) {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state, ready, invoke } = useStocks(ctx);
    const leadId = state.settings.stocks[0]?.id ?? "";

    const trendMissing = ready && leadId !== "" && !state.trends?.[leadId];
    useEffect(() => {
      if (trendMissing) invoke(METHODS.getTrend, { id: leadId });
    }, [trendMissing, leadId, state.updatedAt, invoke]);

    return (
      <StockWidget
        state={state}
        width={width}
        height={height}
        onOpenPage={openPage}
        onOpenSettings={openSettings}
      />
    );
  }

  ctx.slots.add("island.page/v1", { id: PAGE_ID, title: PAGE_TITLE, component: StockPage, icon: StockIcon });
  ctx.slots.add("island.collapsed/v1", {
    id: "stock-bar",
    hideable: true,
    opens: PAGE_ID,
    label: PAGE_TITLE,
    component: StockCollapsed,
  });

  try {
    ctx.slots.add("island.widget/v1", {
      id: PAGE_ID,
      sizes: ["s", "m", "l", "w"],
      label: PAGE_TITLE,
      icon: StockIcon,
      component: StockWidgetSlot,
    });
  } catch (error) {
    console.info("[stock] this Fuyu cannot take panel widgets yet", error);
  }
}
