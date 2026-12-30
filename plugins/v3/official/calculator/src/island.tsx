import type { Context } from "@fuyu/plugin-base";
import { useEffect, useRef, useSyncExternalStore } from "react";
import { CalculatorIcon } from "./icons.tsx";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { PAGE_ID, shownTab, visibleTabs, type Tab } from "./model.ts";
import { BmiPanel } from "./panels/BmiPanel.tsx";
import { CalcPanel } from "./panels/CalcPanel.tsx";
import { CurrencyPanel } from "./panels/CurrencyPanel.tsx";
import { DatePanel } from "./panels/DatePanel.tsx";
import { KinshipPanel } from "./panels/KinshipPanel.tsx";
import { LoanPanel } from "./panels/LoanPanel.tsx";
import { PaperPanel } from "./panels/PaperPanel.tsx";
import { RadixPanel } from "./panels/RadixPanel.tsx";
import { TaxPanel } from "./panels/TaxPanel.tsx";
import { UnitPanel } from "./panels/UnitPanel.tsx";
import { UpperPanel } from "./panels/UpperPanel.tsx";
import { PAGE_TITLE, text } from "./text.ts";
import { UNIT_CATEGORIES, type UnitCategory } from "./units.ts";
import { usePrefs, type PrefsApi } from "./usePrefs.ts";
import "./styles.css";
import "./nav.css";
import "./panels.css";
import "./keypad.css";
import "./paper.css";

function isUnitTab(tab: Tab): tab is UnitCategory {
  return (UNIT_CATEGORIES as string[]).includes(tab);
}

function Panel({ tab, api, host }: { tab: Tab; api: PrefsApi; host: Context["host"] }) {
  if (isUnitTab(tab)) return <UnitPanel key={tab} api={api} category={tab} />;
  switch (tab) {
    case "paper":
      return <PaperPanel api={api} />;
    case "currency":
      return <CurrencyPanel api={api} host={host} />;
    case "date":
      return <DatePanel api={api} />;
    case "radix":
      return <RadixPanel api={api} />;
    case "upper":
      return <UpperPanel api={api} />;
    case "tax":
      return <TaxPanel api={api} />;
    case "loan":
      return <LoanPanel api={api} />;
    case "kinship":
      return <KinshipPanel api={api} />;
    case "bmi":
      return <BmiPanel api={api} />;
    default:
      return <CalcPanel api={api} host={host} />;
  }
}

function navLabel(tab: Tab): string {
  return text.nav[tab] ?? text.tabs[tab];
}

export default function apply(ctx: Context) {
  bindLocale(ctx);

  function CalculatorPage() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const api = usePrefs(ctx);
    const tab = shownTab(api.prefs.tab, api.prefs.settings);
    const tabs = visibleTabs(api.prefs.settings);
    const current = useRef<HTMLButtonElement | null>(null);
    const body = useRef<HTMLElement | null>(null);
    const first = useRef(true);
    useEffect(() => {
      current.current?.scrollIntoView?.({ block: "nearest" });
      if (first.current) {
        first.current = false;
        if (tab !== "calc") return;
      }
      const target = body.current?.querySelector<HTMLElement>("input:not([type=checkbox]), select, textarea");
      target?.focus({ preventScroll: true });
    }, [tab]);
    const move = (step: number) => {
      const index = tabs.indexOf(tab);
      const next = tabs[(index + step + tabs.length) % tabs.length];
      api.update({ tab: next });
    };
    return (
      <div className="fuyu-calc">
        <nav
          className="fuyu-calc__nav"
          aria-label={text.title}
          onKeyDown={(event) => {
            const step = { ArrowDown: 2, ArrowUp: -2, ArrowRight: 1, ArrowLeft: -1 }[event.key];
            if (!step) return;
            event.preventDefault();
            move(step);
          }}
        >
          {tabs.map((item) => (
            <button
              key={item}
              ref={item === tab ? current : undefined}
              type="button"
              className={item === tab ? "fuyu-calc__tab is-on" : "fuyu-calc__tab"}
              title={text.tabs[item]}
              tabIndex={item === tab ? 0 : -1}
              aria-current={item === tab ? "page" : undefined}
              onClick={() => api.update({ tab: item })}
            >
              {navLabel(item)}
            </button>
          ))}
        </nav>
        <section ref={body} className="fuyu-calc__body" aria-label={text.tabs[tab]}>
          {api.error && <p role="alert" className="fuyu-calc__note fuyu-calc__warn">{api.error}</p>}
          <Panel tab={tab} api={api} host={ctx.host} />
        </section>
      </div>
    );
  }

  ctx.slots.add("island.page/v1", { id: PAGE_ID, title: PAGE_TITLE, component: CalculatorPage, icon: CalculatorIcon });
}
