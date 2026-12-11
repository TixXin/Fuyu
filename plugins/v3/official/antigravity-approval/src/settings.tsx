import type { Context } from "@fuyu/plugin-base";
import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { DEFAULT_CONFIG, METHODS, normalizePrefixes, TOPICS, type ApprovalConfig, type ApprovalMode, type ApprovalState } from "./model.ts";
import { TEXT } from "./text.ts";
import "./styles.css";

const MODES: ApprovalMode[] = ["turbo", "strict"];

const INITIAL: ApprovalState = { config: DEFAULT_CONFIG, installed: false, problem: null, recent: [], updatedAt: 0 };

function Check({ label, hint, checked, disabled, radio, onChange }: { label: string; hint?: string; checked: boolean; disabled?: boolean; radio?: string; onChange: (on: boolean) => void }) {
  return (
    <div className="fuyu-agy-approval__stack">
      <label className="fuyu-agy-approval__check">
        <input type={radio ? "radio" : "checkbox"} name={radio} checked={checked} disabled={disabled} onChange={(event) => onChange(event.target.checked)} />
        <span>{label}</span>
      </label>
      {hint && <p className="fuyu-agy-approval__hint fuyu-agy-approval__indent">{hint}</p>}
    </div>
  );
}

function clock(ms: number, locale: string): string {
  try {
    return new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit" }).format(ms);
  } catch {
    return new Date(ms).toLocaleTimeString();
  }
}

export default function apply(ctx: Context) {
  bindLocale(ctx);
  function AntigravityApprovalSection() {
    const locale = useSyncExternalStore(onLocaleChange, currentLocale);
    const copy = TEXT[locale];
    const [state, setState] = useState<ApprovalState>(INITIAL);
    const take = useCallback((next: ApprovalState) => {
      setState((prev) => (next.updatedAt >= prev.updatedAt ? next : prev));
    }, []);
    const call = useCallback((method: string, params?: unknown) => ctx.host.call<ApprovalState>(method, params).then(take, () => undefined), [take]);

    useEffect(() => {
      const off = ctx.host.on(TOPICS.state, take);
      void call(METHODS.state);
      return () => {
        void off();
      };
    }, [take, call]);

    const patch = (next: Partial<ApprovalConfig>) => {
      setState((prev) => ({ ...prev, config: { ...prev.config, ...next } }));
      void call(METHODS.setConfig, next);
    };

    const { config } = state;
    const strict = config.mode === "strict";
    const [prefixDraft, setPrefixDraft] = useState<string | null>(null);
    const savePrefixes = () => {
      if (prefixDraft === null) return;
      patch({ allowPrefixes: normalizePrefixes(prefixDraft.split(/\r?\n/)) ?? [] });
      setPrefixDraft(null);
    };
    const status = state.problem ? copy.problems[state.problem] : state.installed ? copy.statusOn : copy.statusOff;

    return (
      <section className="fuyu-agy-approval">
        <div className="fuyu-agy-approval__group">
          <h3 className="fuyu-agy-approval__title">{copy.title}</h3>
          <p className="fuyu-agy-approval__hint">{copy.hint}</p>
          <p className={state.problem ? "fuyu-agy-approval__status is-error" : "fuyu-agy-approval__status"}>{status}</p>
        </div>

        <div className="fuyu-agy-approval__group" role="radiogroup" aria-label={copy.modeTitle}>
          <h3 className="fuyu-agy-approval__title">{copy.modeTitle}</h3>
          {MODES.map((mode) => (
            <Check key={mode} radio="fuyu-agy-approval-mode" label={copy.modes[mode].label} hint={copy.modes[mode].hint} checked={config.mode === mode} onChange={(on) => on && patch({ mode })} />
          ))}
        </div>

        <div className="fuyu-agy-approval__group">
          <Check label={copy.skipReadOnly} hint={copy.skipReadOnlyHint} checked={config.skipReadOnly} disabled={!strict} onChange={(skipReadOnly) => patch({ skipReadOnly })} />
          <Check label={copy.followCliRules} hint={copy.followCliRulesHint} checked={config.followCliRules} disabled={!strict} onChange={(followCliRules) => patch({ followCliRules })} />
          <label className="fuyu-agy-approval__stack">
            <span>{copy.prefixes}</span>
            <textarea
              className="fuyu-agy-approval__prefixes"
              rows={3}
              spellCheck={false}
              disabled={!strict}
              placeholder={copy.prefixesPlaceholder}
              value={prefixDraft ?? config.allowPrefixes.join("\n")}
              onChange={(event) => setPrefixDraft(event.target.value)}
              onBlur={savePrefixes}
            />
            <span className="fuyu-agy-approval__hint">{copy.prefixesHint}</span>
          </label>
        </div>

        <div className="fuyu-agy-approval__group">
          <h3 className="fuyu-agy-approval__title">{copy.recentTitle}</h3>
          {state.recent.length === 0 ? (
            <p className="fuyu-agy-approval__hint">{copy.recentEmpty}</p>
          ) : (
            <ul className="fuyu-agy-approval__list">
              {state.recent.map((item) => (
                <li key={`${item.at}-${item.command}`} className="fuyu-agy-approval__item">
                  <span className="fuyu-agy-approval__time">{clock(item.at, locale)}</span>
                  <code className="fuyu-agy-approval__command" title={item.command}>{item.command}</code>
                  <span className={`fuyu-agy-approval__badge is-${item.verdict}`}>{copy.verdicts[item.verdict]}</span>
                </li>
              ))}
            </ul>
          )}
        </div>

        <div className="fuyu-agy-approval__group">
          <h3 className="fuyu-agy-approval__title">{copy.limitsTitle}</h3>
          <ul className="fuyu-agy-approval__limits">
            {copy.limits.map((line) => (
              <li key={line} className="fuyu-agy-approval__hint">{line}</li>
            ))}
          </ul>
        </div>
      </section>
    );
  }

  ctx.slots.add("settings.section/v1", {
    id: "@fuyu/antigravity-approval",
    category: "pluginsV3",
    component: AntigravityApprovalSection,
  });
}
