import type { Context } from "@fuyu/plugin-base";
import { Fragment, useCallback, useEffect, useState, useSyncExternalStore } from "react";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { commitConfigPatch, DEFAULT_CONFIG, mergePrefixes, METHODS, MODES, normalizePrefixes, TOPICS, type ApprovalConfig, type ApprovalState } from "./model.ts";
import { TEXT } from "./text.ts";
import "./styles.css";

type PrefixDraft = { seen: string[]; text: string };

const linesOf = (text: string) => normalizePrefixes(text.split(/\r?\n/)) ?? [];

const INITIAL: ApprovalState = { config: DEFAULT_CONFIG, settingsLost: false, ai: null, installed: false, problem: null, recent: [], updatedAt: 0 };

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
    const [saveError, setSaveError] = useState<string | null>(null);
    const [prefixDraft, setPrefixDraft] = useState<PrefixDraft | null>(null);
    const take = useCallback((next: ApprovalState) => {
      setState((prev) => (next.updatedAt >= prev.updatedAt ? next : prev));
    }, []);
    const refreshState = useCallback(() => ctx.host.call<ApprovalState>(METHODS.state).then(
      (next) => {
        take(next);
        return next.config;
      },
      () => null,
    ), [take]);

    useEffect(() => {
      const off = ctx.host.on(TOPICS.state, take);
      void refreshState();
      return () => {
        void off();
      };
    }, [take, refreshState]);

    const patch = (next: Partial<ApprovalConfig>, draft: PrefixDraft | null = null) => {
      const before = state.config;
      setSaveError(null);
      setState((prev) => ({ ...prev, config: { ...prev.config, ...next } }));
      void commitConfigPatch((method, params) => ctx.host.call<ApprovalState>(method, params), before, next).then((result) => {
        if (result.ok) {
          take(result.state);
          if (draft) setPrefixDraft((shown) => (shown === draft ? null : shown));
          return;
        }
        setState((prev) => ({ ...prev, config: result.config }));
        setSaveError(result.error);
        void refreshState().then((saved) => {
          if (!draft || !saved) return;
          const seen = saved.allowPrefixes;
          setPrefixDraft((shown) => (shown === draft ? { seen, text: mergePrefixes(draft.seen, linesOf(draft.text), seen).join("\n") } : shown));
        });
      });
    };

    const { config } = state;
    const checking = config.mode !== "turbo";
    const aiReady = state.ai?.ready === true;
    const savePrefixes = () => {
      if (prefixDraft === null) return;
      patch({ allowPrefixes: mergePrefixes(prefixDraft.seen, linesOf(prefixDraft.text), config.allowPrefixes) }, prefixDraft);
    };
    const status = state.problem ? copy.problems[state.problem] : state.installed ? copy.statusOn : copy.statusOff;

    return (
      <section className="fuyu-agy-approval">
        <div className="fuyu-agy-approval__group">
          <h3 className="fuyu-agy-approval__title">{copy.title}</h3>
          <p className="fuyu-agy-approval__hint">{copy.hint}</p>
          <p className={state.problem ? "fuyu-agy-approval__status is-error" : "fuyu-agy-approval__status"}>{status}</p>
          {state.settingsLost && (
            <p role="alert" className="fuyu-agy-approval__status is-error">
              {copy.settingsLost}
            </p>
          )}
          {saveError && (
            <p role="alert" className="fuyu-agy-approval__status is-error">
              {copy.saveFailed(saveError)}
            </p>
          )}
        </div>

        <div className="fuyu-agy-approval__group" role="radiogroup" aria-label={copy.modeTitle}>
          <h3 className="fuyu-agy-approval__title">{copy.modeTitle}</h3>
          {MODES.map((mode) => (
            <Fragment key={mode}>
              <Check
                radio="fuyu-agy-approval-mode"
                label={copy.modes[mode].label}
                hint={copy.modes[mode].hint}
                checked={!state.settingsLost && config.mode === mode}
                disabled={mode === "triage" && !aiReady && config.mode !== "triage"}
                onChange={(on) => on && patch({ mode })}
              />
              {mode !== "triage" ? null : !aiReady ? (
                <p className="fuyu-agy-approval__hint fuyu-agy-approval__indent is-error">{copy.aiNotReady}</p>
              ) : config.mode !== "triage" ? null : state.ai?.local ? (
                <p className="fuyu-agy-approval__hint fuyu-agy-approval__indent">{copy.aiLocal}</p>
              ) : (
                <div className="fuyu-agy-approval__indent">
                  <Check label={copy.allowCloudAi} hint={copy.allowCloudAiHint} checked={config.allowCloudAi} onChange={(allowCloudAi) => patch({ allowCloudAi })} />
                </div>
              )}
            </Fragment>
          ))}
        </div>

        <div className="fuyu-agy-approval__group">
          <Check label={copy.skipReadOnly} hint={copy.skipReadOnlyHint} checked={config.skipReadOnly} disabled={!checking} onChange={(skipReadOnly) => patch({ skipReadOnly })} />
          <Check label={copy.followCliRules} hint={copy.followCliRulesHint} checked={config.followCliRules} disabled={!checking} onChange={(followCliRules) => patch({ followCliRules })} />
          <label className="fuyu-agy-approval__stack">
            <span>{copy.prefixes}</span>
            <textarea
              className="fuyu-agy-approval__prefixes"
              rows={3}
              spellCheck={false}
              disabled={!checking}
              placeholder={copy.prefixesPlaceholder}
              value={prefixDraft?.text ?? config.allowPrefixes.join("\n")}
              onChange={(event) => setPrefixDraft({ seen: prefixDraft?.seen ?? config.allowPrefixes, text: event.target.value })}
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
