import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, Search, X } from "lucide-react";
import type { SettingsLayoutProps } from "../../../features/plugin-kernel/settingsSlots";
import { useTranslation } from "../../../i18n";
import { isImeKey } from "../../../lib/imeKey";
import { isMacOS } from "../../../lib/platform";
import type { SettingsCategory } from "../categories";
import { pageTitle } from "../island-first/pageTitle";
import { useLayoutSearch } from "../island-first/useLayoutSearch";
import { useBuiltinSettingsLayout } from "../slots/builtinLayoutContext";
import { SettingsPageStack } from "../stack/SettingsPageStack";
import { SevenModules } from "./SevenModules";
import {
  firstEntryPage,
  firstModulePage,
  firstSegmentPage,
  SEVEN_ENTRIES,
  SEVEN_HOME,
  SEVEN_MODULES,
  sevenEntryPages,
  sevenPages,
  sevenPlaceOf,
  sevenSegmentPages,
  type SevenEntry,
  type SevenEntryId,
  type SevenModule,
  type SevenSegment,
} from "./sevenNav";
import { SevenRail } from "./SevenRail";
import { SevenResults, type SevenExtraPage } from "./SevenResults";
import { SevenSegments } from "./SevenSegments";
import { useSevenMode } from "./useSevenMode";
import "../LayoutEditor.css";
import "./SevenLayout.css";

const PLACED: ReadonlySet<string> = new Set<string>(sevenPages());
const EXTRAS_ENTRY: SevenEntryId = "system";

function CompactSearchBar({ query, placeholder, clearLabel, onQuery, onClose }: {
  query: string;
  placeholder: string;
  clearLabel: string;
  onQuery: (value: string) => void;
  onClose: () => void;
}) {
  return (
    <label className="seven-search seven-search--bar">
      <Search size={14} aria-hidden="true" />
      <input
        autoFocus
        data-settings-search
        value={query}
        placeholder={placeholder}
        aria-label={placeholder}
        onChange={(event) => onQuery(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.key !== "Escape" || isImeKey(event)) return;
          event.stopPropagation();
          event.preventDefault();
          onClose();
        }}
      />
      <button type="button" aria-label={clearLabel} onClick={onClose}>
        <X size={12} aria-hidden="true" />
      </button>
    </label>
  );
}

export function SevenLayout(props: SettingsLayoutProps) {
  const builtin = useBuiltinSettingsLayout();
  const s = useTranslation().settings;
  const text = s.layoutNav;
  const root = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const mode = useSevenMode(root);
  const [query, setQuery] = useState("");
  const [finding, setFinding] = useState(false);
  const [moduleStep, setModuleStep] = useState<"list" | "detail">("detail");
  const lastEntry = useRef<Partial<Record<SevenEntryId, SettingsCategory>>>({});
  const lastModulePage = useRef<SettingsCategory | null>(null);
  const category = props.activeCategory as SettingsCategory;
  const { onSelectCategory, onFocusRow } = props;
  const usable = builtin.available;

  const extras = useMemo<SevenExtraPage[]>(
    () => props.categories.filter((item) => !PLACED.has(item.id) && !item.parent && item.available).map((item) => ({ id: item.id as SettingsCategory, label: item.label })),
    [props.categories],
  );
  const place = sevenPlaceOf(category);
  const extra = place ? undefined : extras.find((item) => item.id === category);
  const entry = place?.entry ?? SEVEN_ENTRIES.find((item) => item.id === EXTRAS_ENTRY)!;
  const hits = useLayoutSearch(query, usable, builtin.hidden);
  const searching = query.trim() !== "";
  const compact = mode !== "wide";
  const narrow = mode === "narrow";

  useEffect(() => {
    if (!place?.subPage) lastEntry.current[entry.id] = category;
    if (place?.segment?.id === "modulesMine") lastModulePage.current = category;
  }, [entry.id, category, place?.subPage, place?.segment?.id]);
  useEffect(() => {
    if (mode === "wide") setFinding(false);
  }, [mode]);
  useEffect(() => {
    if (!compact) return;
    const onKeyDown = (event: KeyboardEvent) => {
      const primary = isMacOS ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
      if (!primary || event.altKey || event.shiftKey || event.key.toLowerCase() !== "k") return;
      event.preventDefault();
      setFinding(true);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [compact]);

  const unreadEntries = useMemo(() => {
    const unread = props.whatsNew.unreadPages;
    const ids = SEVEN_ENTRIES.filter((item) => sevenEntryPages(item).some((page) => unread.has(page))).map((item) => item.id);
    if (extras.some((item) => unread.has(item.id))) ids.push(EXTRAS_ENTRY);
    return new Set<SevenEntryId>(ids);
  }, [props.whatsNew.unreadPages, extras]);

  const modulesSummary = useMemo(() => {
    const availableSwitches = props.featureSwitches.filter((sw) => sw.available);
    return { on: availableSwitches.filter((sw) => sw.enabled).length, total: availableSwitches.length };
  }, [props.featureSwitches]);

  const closeSearch = () => {
    setQuery("");
    setFinding(false);
  };
  const go = (page: SettingsCategory) => {
    closeSearch();
    setModuleStep("detail");
    onSelectCategory(page);
  };
  const chooseEntry = (next: SevenEntry) => {
    closeSearch();
    if (next.id === entry.id) {
      if (place?.subPage) onSelectCategory(firstEntryPage(next, usable) ?? SEVEN_HOME);
      else if (narrow && place?.segment?.id === "modulesMine") setModuleStep("list");
      return;
    }
    const remembered = lastEntry.current[next.id];
    const target = (remembered && usable(remembered) ? remembered : null) ?? firstEntryPage(next, usable) ?? (next.id === EXTRAS_ENTRY ? extras[0]?.id ?? null : null);
    if (!target) return;
    setModuleStep(narrow && sevenPlaceOf(target)?.segment?.id === "modulesMine" ? "list" : "detail");
    onSelectCategory(target);
  };
  const chooseSegment = (segment: SevenSegment) => {
    closeSearch();
    if (segment.id === place?.segment?.id) {
      if (narrow && segment.id === "modulesMine") setModuleStep("list");
      return;
    }
    const remembered = segment.id === "modulesMine" ? lastModulePage.current : null;
    const target = (remembered && usable(remembered) ? remembered : null) ?? firstSegmentPage(segment, usable);
    if (!target) return;
    setModuleStep(narrow && segment.id === "modulesMine" ? "list" : "detail");
    onSelectCategory(target);
  };
  const chooseModule = (mod: SevenModule) => {
    closeSearch();
    if (mod.pages.includes(category)) {
      setModuleStep("detail");
      return;
    }
    const target = firstModulePage(mod, usable);
    if (target) go(target);
  };

  const entryLabel = text.seven.entries[entry.id];
  const isSubPage = Boolean(place?.subPage);
  const title = isSubPage ? pageTitle(s.categories, category) : entryLabel;
  const visibleSegments = (entry.segments ?? []).filter((segment) => sevenSegmentPages(segment).some(usable));
  const entryExtras = entry.id === EXTRAS_ENTRY ? extras : [];
  const hasSegments = !isSubPage && (visibleSegments.length > 0 || entryExtras.length > 0);
  const isModulesWorkbench = !searching && place?.segment?.id === "modulesMine" && place.module !== null;
  const stackPages = place ? (place.subPage ? [category] : place.segment ? sevenSegmentPages(place.segment) : entry.pages ?? [category]) : [category];

  return (
    <div className="seven" ref={root} data-mode={mode} data-tauri-drag-region>
      {props.windowControls}
      {props.devBar}
      <SevenRail
        entries={SEVEN_ENTRIES}
        active={searching ? null : entry.id}
        compact={compact}
        query={query}
        changedCount={builtin.changedCount}
        modulesSummary={modulesSummary}
        unreadEntries={unreadEntries}
        onQuery={setQuery}
        onEntry={chooseEntry}
        onChanged={() => go("changed")}
        onOpenSearch={() => setFinding(true)}
      />
      <div className="seven-main">
        {compact && (finding || searching) ? (
          <CompactSearchBar query={query} placeholder={s.categories.search.placeholder} clearLabel={s.categories.search.clear} onQuery={setQuery} onClose={closeSearch} />
        ) : null}
        {searching ? (
          <SevenResults hits={hits} extras={extras} onOpen={(page, rowTitle) => { closeSearch(); setModuleStep("detail"); onFocusRow(page, rowTitle); }} />
        ) : (
          <section className="seven-content" data-entry={entry.id} data-page={category}>
            <header className="seven-content__head" data-tauri-drag-region>
              {isSubPage ? (
                <button className="seven-back" type="button" aria-label={s.categories.backTo(text.seven.entries.overview)} title={s.categories.backTo(text.seven.entries.overview)} onClick={() => go(SEVEN_HOME)}>
                  <ArrowLeft size={17} strokeWidth={1.9} aria-hidden="true" />
                </button>
              ) : null}
              <h1 className="settings-page__title" data-tauri-drag-region>{title}</h1>
              <div className="settings-page__actions">{props.titleAction}{props.layoutSwitch}</div>
            </header>
            {hasSegments ? (
              <SevenSegments
                entryLabel={entryLabel}
                segments={visibleSegments}
                extras={entryExtras}
                activeSegmentId={place?.segment?.id ?? null}
                activeExtraId={extra?.id ?? null}
                unread={props.whatsNew.unreadPages}
                onSelectSegment={chooseSegment}
                onSelectExtra={go}
              />
            ) : null}
            {isModulesWorkbench && place?.module ? (
              <SevenModules
                modules={SEVEN_MODULES}
                activeModule={place.module}
                activePage={category}
                narrow={narrow}
                step={moduleStep}
                switches={props.featureSwitches}
                usable={usable}
                off={(page) => builtin.hidden.has(page)}
                unread={props.whatsNew.unreadPages}
                onSelectModule={chooseModule}
                onSelectPage={onSelectCategory}
                onBack={() => setModuleStep("list")}
              />
            ) : (
              <div className="seven-content__scroll" ref={scroller}>
                <SettingsPageStack pages={stackPages} active={category} scroller={scroller} onSelect={onSelectCategory} />
              </div>
            )}
          </section>
        )}
      </div>
    </div>
  );
}
