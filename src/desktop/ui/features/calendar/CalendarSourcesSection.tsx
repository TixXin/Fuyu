import { useCallback, useEffect, useState } from "react";
import { ChevronDown, ChevronRight, Eye, EyeOff, Plus, Trash2 } from "lucide-react";
import { useErrorText, useTranslation } from "../../i18n";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { IntegrationHealthBadge } from "../../components/settings/IntegrationHealthBadge";
import { SettingsLinkButton } from "../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsSelect } from "../../components/settings/SettingsSelect";
import { useFlash } from "../../components/settings/useFlash";
import {
  addCalendarSource,
  cancelGraphCalendarAuth,
  getCalendarEvents,
  graphCalendarConfigured,
  listCalendarSources,
  removeCalendarSource,
  startGraphCalendarAuth,
  type CalendarSnapshot,
  type CalendarSource,
} from "./api";
import { addChinaHolidays, addHolidayRegion, hasChinaHolidays, hasHolidayRegion, HOLIDAY_REGIONS, type HolidayRegionId } from "./holidays";
import { CALENDAR_PRESETS, guessKind, needsServer, presetOf, type CalendarService } from "./presets";
import { notifyCalendarRefresh } from "./storage";
import { SubCalendarList } from "./SubCalendarList";
import { needsReauth, refreshMinutes, sourceHealth, sourceSync, syncTime } from "./syncStatus";
import { useCalendarPrefs } from "./useCalendarPrefs";
import "./CalendarSourcesSection.css";

const EMPTY_FORM = { name: "", address: "", username: "", password: "" };

export function CalendarSourcesSection() {
  const t = useTranslation();
  const text = t.settings.calendar;
  const healthText = t.settings.integrationHealth;
  const errorText = useErrorText();
  const [prefs, setPrefs] = useCalendarPrefs();
  const [sources, setSources] = useState<CalendarSource[]>([]);
  const [expandedIds, setExpandedIds] = useState<ReadonlySet<string>>(() => new Set());
  const [service, setService] = useState<CalendarService>("feishu");
  const [holidayRegion, setHolidayRegion] = useState<HolidayRegionId>("us");
  const [form, setForm] = useState(EMPTY_FORM);
  const [adding, setAdding] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [refreshed, flashRefreshed] = useFlash<boolean>();
  const [state, setState] = useState<{ busy: boolean; error: string }>({ busy: false, error: "" });
  const [sync, setSync] = useState<CalendarSnapshot | null>(null);
  const [listError, setListError] = useState("");
  const [graphReady, setGraphReady] = useState(false);

  const reload = useCallback(async () => {
    try {
      const listed = await listCalendarSources();
      setSources(Array.isArray(listed) ? listed : []);
      setListError("");
    } catch (error) {
      console.error("Failed to list calendars", error);
      setListError(errorText(error));
    }
  }, [errorText]);
  useEffect(() => {
    void reload();
  }, [reload]);

  useEffect(() => {
    graphCalendarConfigured().then(setGraphReady, () => setGraphReady(false));
  }, []);

  const readSync = useCallback(async (refresh: boolean) => {
    try {
      const read = await getCalendarEvents(refresh);
      setSync(read && Array.isArray(read.problems) ? read : null);
      return true;
    } catch (error) {
      console.error("Failed to read the calendar sync state", error);
      setListError(errorText(error));
      return false;
    }
  }, [errorText]);
  useEffect(() => {
    if (sources.length > 0) void readSync(false);
  }, [readSync, sources.length]);

  const refreshSources = async (flash = true) => {
    setRefreshing(true);
    try {
      const read = await readSync(true);
      await reload();
      notifyCalendarRefresh();
      if (flash && read) flashRefreshed(true);
    } finally {
      setRefreshing(false);
    }
  };
  const syncLine = (id: string) => {
    const status = sourceSync(sync, id);
    const now = Date.now();
    if (status.state === "synced") return { text: text.syncedAt(syncTime(status.syncedAt, now)), failed: false };
    if (status.state === "failed") return { text: text.syncFailed(errorText(status.problem.message), status.syncedAt ? syncTime(status.syncedAt, now) : null), failed: true };
    return { text: status.state === "syncing" ? text.syncing : text.notSynced, failed: false };
  };

  const preset = presetOf(service);
  const kind = service === "other" ? guessKind(form.address) : preset.kind;
  const askServer = needsServer(preset, kind);
  const run = async (action: () => Promise<unknown>, after?: () => void) => {
    setState({ busy: true, error: "" });
    try {
      await action();
      after?.();
      setState({ busy: false, error: "" });
      await reload();
    } catch (error) {
      setState({ busy: false, error: errorText(error) });
    }
  };
  const add = () =>
    run(
      () =>
        addCalendarSource({
          kind,
          name: form.name.trim() || text.services[service],
          url: kind === "caldav" ? (askServer ? form.address : preset.server) : "",
          username: form.username,
          secret: kind === "ics" ? form.address : form.password,
        }),
      () => {
        setForm(EMPTY_FORM);
        setAdding(false);
      },
    );
  const signIn = (name?: string, sourceId?: string) =>
    run(
      () => startGraphCalendarAuth(name, sourceId),
      () => {
        setForm(EMPTY_FORM);
        setAdding(false);
        notifyCalendarRefresh();
        void readSync(true);
      },
    );
  const toggleSourceHidden = (name: string) => {
    const key = name.trim();
    if (!key) return;
    const hidden = new Set(prefs.hiddenCalendars);
    if (hidden.has(key)) hidden.delete(key);
    else hidden.add(key);
    setPrefs({ ...prefs, hiddenCalendars: [...hidden] });
  };
  const remove = async (id: string) => {
    try {
      await removeCalendarSource(id);
    } catch (error) {
      console.error("Failed to remove the calendar", error);
    }
    await reload();
  };
  const field = (key: keyof typeof EMPTY_FORM, label: string, placeholder: string, type = "text") => (
    <label className="calendar-form__field">
      <span>{label}</span>
      <input
        type={type}
        value={form[key]}
        placeholder={placeholder}
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => setForm({ ...form, [key]: event.currentTarget.value })}
      />
    </label>
  );
  const graph = kind === "microsoftGraph";
  const ready =
    graph
      ? graphReady
      : kind === "ics" ? form.address.trim() !== "" : form.username.trim() !== "" && form.password.trim() !== "" && (!askServer || form.address.trim() !== "");
  const holidaysAdded = hasChinaHolidays(sources);
  const regionName = text.holidayRegionName(text.holidayRegions[holidayRegion]);
  const regionAdded = hasHolidayRegion(sources, holidayRegion, [regionName]);
  const showForm = adding || sources.length === 0;

  return (
    <>
      <SettingsGroup
        title={text.sources}
        action={
          sources.length > 0 ? (
            <span className="calendar-source__header-actions">
              <SettingsLinkButton disabled={state.busy || refreshing} onClick={() => void refreshSources()}>
                {refreshed ? text.refreshed : refreshing ? text.refreshing : text.refreshNow}
              </SettingsLinkButton>
              <SettingsLinkButton disabled={holidaysAdded || state.busy} onClick={() => void run(() => addChinaHolidays(text.holidaysName))}>
                {holidaysAdded ? text.holidaysAdded : text.addHolidays}
              </SettingsLinkButton>
            </span>
          ) : (
            <SettingsLinkButton disabled={holidaysAdded || state.busy} onClick={() => void run(() => addChinaHolidays(text.holidaysName))}>
              {holidaysAdded ? text.holidaysAdded : text.addHolidays}
            </SettingsLinkButton>
          )
        }
      >
        {sources.map((source) => {
          const subs = source.calendars ?? [];
          const hasSubs = subs.length > 0;
          const expanded = expandedIds.has(source.id);
          const health = sourceHealth(sync, source.id);
          const syncInfo = syncLine(source.id);
          const failed = health !== null ? health.status !== "ok" : syncInfo.failed;
          const sourceKey = source.name.trim();
          const sourceHidden = !hasSubs && Boolean(sourceKey) && prefs.hiddenCalendars.includes(sourceKey);
          const hiddenSubCount = hasSubs ? subs.filter((sub) => prefs.hiddenCalendars.includes(sub.name.trim())).length : 0;
          const allHidden = sourceHidden || (hasSubs && hiddenSubCount === subs.length);
          const toggleExpand = () => {
            setExpandedIds((current) => {
              const next = new Set(current);
              if (next.has(source.id)) next.delete(source.id);
              else next.add(source.id);
              return next;
            });
          };
          return (
            <div key={source.id} className={`calendar-source__block${allHidden ? " calendar-source__block--hidden" : ""}`}>
              <SettingsRow
                searchable={false}
                title={
                  <span className="calendar-source__title">
                    <span>{source.name}</span>
                    {sourceHidden && <span className="calendar-source__hidden-tag">{text.sourceHidden}</span>}
                  </span>
                }
                description={
                  <>
                    {source.kind === "ics" ? text.icsFrom(source.host) : `${source.username} · ${source.host}`}
                    <span className={`calendar-source__sync${syncInfo.failed ? " calendar-source__sync--failed" : ""}`}>{syncInfo.text}</span>
                  </>
                }
                control={
                  <span className="calendar-source__row-controls">
                    <IntegrationHealthBadge health={health} showOk />
                    {needsReauth(source, sync) && (
                      <SettingsLinkButton disabled={state.busy} onClick={() => void signIn(undefined, source.id)}>
                        {text.graphReauth}
                      </SettingsLinkButton>
                    )}
                    {failed && (
                      <SettingsLinkButton
                        disabled={state.busy || refreshing}
                        onClick={() => void refreshSources(false)}
                      >
                        {refreshing ? healthText.retrying : healthText.retry}
                      </SettingsLinkButton>
                    )}
                    {hasSubs ? (
                      <button
                        className="calendar-source__expand"
                        type="button"
                        aria-expanded={expanded}
                        onClick={toggleExpand}
                      >
                        {expanded ? <ChevronDown size={13} strokeWidth={2.2} aria-hidden="true" /> : <ChevronRight size={13} strokeWidth={2.2} aria-hidden="true" />}
                        {hiddenSubCount > 0 ? text.subCalendarsHiddenCount(subs.length, hiddenSubCount) : text.subCalendarsCount(subs.length)}
                      </button>
                    ) : (
                      <button
                        className="calendar-source__vis"
                        type="button"
                        aria-pressed={!sourceHidden}
                        aria-label={text.sourceShow(source.name)}
                        onClick={() => toggleSourceHidden(source.name)}
                      >
                        {sourceHidden ? <EyeOff size={14} strokeWidth={2.1} aria-hidden="true" /> : <Eye size={14} strokeWidth={2.1} aria-hidden="true" />}
                      </button>
                    )}
                    <button className="calendar-source__remove" type="button" aria-label={text.remove(source.name)} onClick={() => void remove(source.id)}>
                      <Trash2 size={14} strokeWidth={2.2} aria-hidden="true" />
                    </button>
                  </span>
                }
              />
              {hasSubs && expanded && (
                <SubCalendarList calendars={subs} prefs={prefs} onPrefsChange={setPrefs} />
              )}
            </div>
          );
        })}
        {listError && (
          <SettingsRow searchable={false} title={<span className="calendar-source__sync calendar-source__sync--failed" role="alert">{text.sourcesFailed}</span>} description={listError} />
        )}
        {sources.length > 0 && <SettingsRow searchable={false} title="" description={text.autoSync(refreshMinutes(sync))} />}
        {!showForm && (
          <SettingsRow
            searchable={false}
            title=""
            control={<SettingsLinkButton onClick={() => setAdding(true)}><Plus size={13} strokeWidth={2.2} aria-hidden="true" />{text.add}</SettingsLinkButton>}
          />
        )}
        {showForm && sources.length === 0 && <SettingsRow searchable={false} title={<span className="calendar-source__empty">{text.noSources}</span>} />}
        {showForm && (
          <>
            <SettingsRow
              title={text.service}
              control={
                <SettingsSelect
                  value={service}
                  ariaLabel={text.service}
                  options={CALENDAR_PRESETS.map((option) => ({ value: option.service, label: text.services[option.service] }))}
                  onChange={(next) => {
                    setService(next);
                    setState({ busy: false, error: "" });
                  }}
                />
              }
            />
            <div className="calendar-form">
              <ol className="calendar-form__steps">
                {text.steps[service].map((step) => (
                  <li key={step}>{step}</li>
                ))}
              </ol>
              {kind === "ics" || service === "other"
                ? field("address", service === "other" ? text.addressOrLink : text.link, service === "other" ? text.addressOrLinkPlaceholder : "https://…", kind === "ics" && service !== "other" ? "password" : "text")
                : askServer && field("address", text.server, "https://…")}
              {kind === "caldav" && (
                <>
                  {field("username", text.username, "")}
                  {field("password", text.password, "", "password")}
                </>
              )}
              {field("name", text.name, text.services[service])}
              {graph && !graphReady && <p className="calendar-form__note">{text.graphUnavailable}</p>}
              {state.error && (
                <p className="calendar-form__error" role="alert">
                  {state.error}
                </p>
              )}
              <div className="calendar-form__actions">
                <button
                  className="calendar-form__add"
                  type="button"
                  disabled={!ready || state.busy}
                  onClick={() => void (graph ? signIn(form.name.trim() || undefined) : add())}
                >
                  {state.busy ? (graph ? text.graphSigningIn : text.adding) : graph ? text.graphSignIn : text.addButton}
                </button>
                {graph && state.busy && <SettingsLinkButton onClick={() => void cancelGraphCalendarAuth()}>{text.graphCancel}</SettingsLinkButton>}
                {sources.length > 0 && (
                  <SettingsLinkButton
                    disabled={state.busy}
                    onClick={() => {
                      setAdding(false);
                      setState({ busy: false, error: "" });
                    }}
                  >
                    {text.cancelAdd}
                  </SettingsLinkButton>
                )}
              </div>
            </div>
          </>
        )}
        <SettingsRow
          title={text.holidayRegionsRow}
          hint={text.holidayRegionsHint}
          control={
            <span className="calendar-source__region-controls">
              <SettingsSelect<HolidayRegionId>
                value={holidayRegion}
                ariaLabel={text.holidayRegionsRow}
                options={HOLIDAY_REGIONS.map((region) => ({ value: region.id, label: text.holidayRegions[region.id] }))}
                onChange={setHolidayRegion}
              />
              <SettingsLinkButton
                disabled={regionAdded || state.busy}
                onClick={() => void run(() => addHolidayRegion(holidayRegion, regionName))}
              >
                {regionAdded ? text.regionSubscribed : text.subscribeRegion}
              </SettingsLinkButton>
            </span>
          }
        />
      </SettingsGroup>
    </>
  );
}
