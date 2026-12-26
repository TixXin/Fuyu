import type { Context } from "@fuyu/plugin-base";
import { useMemo, useState, useSyncExternalStore } from "react";
import { providerLabel } from "./agents.ts";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { dayKey, daysBefore, groupByDay, matchesQuery, type HistoryRecord } from "./model.ts";
import { PAGE_TITLE, text } from "./text.ts";
import { useHistory } from "./useHistory.ts";
import "./styles.css";

const PAGE_ID = "@fuyu/agent-history";

type SettingsOpener = { settings?: { open?: () => unknown } };

function settingsOpener(ctx: Context): (() => unknown) | null {
  const holder = (ctx as unknown as SettingsOpener).settings;
  const open = holder?.open;
  return typeof open === "function" ? () => open.call(holder) : null;
}

function clock(ms: number): string {
  const date = new Date(ms);
  return `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
}

function dayLabel(day: string, now: number): string {
  if (day === dayKey(now)) return text.today;
  if (day === daysBefore(now, 1)) return text.yesterday;
  return day;
}

function folderName(cwd: string | null): string {
  if (!cwd) return "";
  const parts = cwd.split(/[\\/]+/).filter(Boolean);
  return parts[parts.length - 1] ?? cwd;
}

function Row({ record, onOpen }: { record: HistoryRecord; onOpen: (record: HistoryRecord) => void }) {
  return (
    <li>
      <button type="button" className="fuyu-ah__row" title={record.cwd ?? undefined} onClick={() => onOpen(record)}>
        <span className="fuyu-ah__row-title">{record.title || text.untitled}</span>
        <span className="fuyu-ah__row-meta">
          <span className="fuyu-ah__tag">{providerLabel(record.provider)}</span>
          {record.remoteHost && <span className="fuyu-ah__tag is-remote">{`${text.remote} · ${record.remoteHost}`}</span>}
          {record.model && <span className="fuyu-ah__tag is-model">{record.model}</span>}
          {record.cwd && <span className="fuyu-ah__dir">{folderName(record.cwd)}</span>}
          <span className="fuyu-ah__time">{clock(record.updatedAt)}</span>
        </span>
      </button>
    </li>
  );
}

export default function apply(ctx: Context) {
  bindLocale(ctx);
  const openSettings = settingsOpener(ctx);

  function HistoryPage() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state, ready, error, load, focus } = useHistory(ctx);
    const [query, setQuery] = useState("");
    const [provider, setProvider] = useState("");
    const [note, setNote] = useState<string | null>(null);
    const keyword = query.trim().toLowerCase();
    const providers = useMemo(() => [...new Set(state.records.map((record) => record.provider))].sort(), [state.records]);
    const groups = useMemo(
      () =>
        groupByDay(
          state.records.filter((record) => (!provider || record.provider === provider) && matchesQuery(record, keyword)),
        ),
      [state.records, provider, keyword],
    );
    const open = (record: HistoryRecord) => {
      setNote(null);
      focus({ provider: record.provider, sessionId: record.sessionId, cwd: record.cwd, title: record.title }).then(
        (answer) => setNote(answer.found ? null : text.focusMiss),
        () => setNote(text.focusFail),
      );
    };

    if (!ready) {
      return (
        <div className="fuyu-ah">
          {error && (
            <div className="fuyu-ah__toolbar">
              <p className="fuyu-ah__note is-warn">{text.loadFail}</p>
              <button type="button" className="fuyu-ah__btn" title={error} onClick={load}>
                {text.retry}
              </button>
            </div>
          )}
        </div>
      );
    }
    const off = state.settings.retentionDays === 0;
    const now = state.at;
    return (
      <div className="fuyu-ah">
        <div className="fuyu-ah__toolbar">
          <input
            type="search"
            className="fuyu-ah__input"
            placeholder={text.searchPlaceholder}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
          <select
            className="fuyu-ah__select"
            aria-label={text.agentsLabel}
            value={provider}
            onChange={(event) => setProvider(event.target.value)}
          >
            <option value="">{text.allAgents}</option>
            {providers.map((item) => (
              <option key={item} value={item}>
                {providerLabel(item)}
              </option>
            ))}
          </select>
          {openSettings && (
            <button type="button" className="fuyu-ah__btn" onClick={() => void openSettings()}>
              {text.settingsTip}
            </button>
          )}
        </div>
        {state.settingsLost && <p className="fuyu-ah__note is-warn">{text.settingsLost}</p>}
        {off && <p className="fuyu-ah__note">{text.off}</p>}
        {!off && !state.settingsLost && state.records.length === 0 && <p className="fuyu-ah__note">{text.empty}</p>}
        {state.records.length > 0 && groups.length === 0 && <p className="fuyu-ah__note">{text.noMatch}</p>}
        <div className="fuyu-ah__list">
          {groups.map((group) => (
            <section key={group.day} className="fuyu-ah__day">
              <h3 className="fuyu-ah__day-title">
                <span>{dayLabel(group.day, now)}</span>
                <span className="fuyu-ah__day-count">{text.count(group.records.length)}</span>
              </h3>
              <ul className="fuyu-ah__items">
                {group.records.map((record) => (
                  <Row key={`${group.day}:${record.key}`} record={record} onOpen={open} />
                ))}
              </ul>
            </section>
          ))}
        </div>
        {(note || error) && <p className="fuyu-ah__note is-warn">{note ?? error}</p>}
      </div>
    );
  }

  ctx.slots.add("island.page/v1", { id: PAGE_ID, title: PAGE_TITLE, component: HistoryPage, icon: HistoryIcon });
}

function HistoryIcon({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M3 12a9 9 0 1 0 3-6.7L3 8" />
      <path d="M3 3v5h5" />
      <path d="M12 7v5l4 2" />
    </svg>
  );
}
