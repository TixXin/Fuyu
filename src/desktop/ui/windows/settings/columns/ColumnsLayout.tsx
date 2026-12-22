import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, Search, X } from "lucide-react";
import type { SettingsLayoutProps } from "../../../features/plugin-kernel/settingsSlots";
import { useTranslation } from "../../../i18n";
import { isImeKey } from "../../../lib/imeKey";
import { isMacOS } from "../../../lib/platform";
import type { SettingsCategory } from "../categories";
import { useLayoutSearch } from "../island-first/useLayoutSearch";
import { useBuiltinSettingsLayout } from "../slots/builtinLayoutContext";
import { SettingsPageStack } from "../stack/SettingsPageStack";
import { ColumnsList, type ColumnsExtraPage } from "./ColumnsList";
import { COLUMNS_AREAS, COLUMNS_HOME, COLUMNS_SKIPPED, columnsLeaves, columnsPages, columnsPlaceOf, firstAreaPage, firstOpenPage, type ColumnsArea, type ColumnsAreaId, type ColumnsLeaf } from "./columnsNav";
import { ColumnsRail } from "./ColumnsRail";
import { ColumnsResults } from "./ColumnsResults";
import { useColumnsMode } from "./useColumnsMode";
import "../LayoutEditor.css";
import "./ColumnsLayout.css";

const PLACED: ReadonlySet<string> = new Set<string>([...columnsPages(), ...COLUMNS_SKIPPED]);
const EXTRAS_AREA: ColumnsAreaId = "general";

export function ColumnsLayout(props: SettingsLayoutProps) {
  const builtin = useBuiltinSettingsLayout();
  const s = useTranslation().settings;
  const text = s.layoutNav;
  const root = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const mode = useColumnsMode(root);
  const [query, setQuery] = useState("");
  const [finding, setFinding] = useState(false);
  const [step, setStep] = useState<"list" | "detail">("detail");
  const last = useRef<Partial<Record<ColumnsAreaId, SettingsCategory>>>({});
  const category = props.activeCategory as SettingsCategory;
  const { onSelectCategory, onFocusRow } = props;
  const usable = builtin.available;
  const extras = useMemo<ColumnsExtraPage[]>(
    () => props.categories.filter((item) => !PLACED.has(item.id) && !item.parent && item.available).map((item) => ({ id: item.id as SettingsCategory, label: item.label })),
    [props.categories],
  );
  const place = columnsPlaceOf(category);
  const extra = place ? undefined : extras.find((item) => item.id === category);
  const area = place?.area ?? COLUMNS_AREAS.find((item) => item.id === EXTRAS_AREA)!;
  const hits = useLayoutSearch(query, usable, builtin.hidden);
  const searching = query.trim() !== "";
  const compact = mode !== "wide";

  useEffect(() => {
    if ((COLUMNS_SKIPPED as readonly string[]).includes(category)) onSelectCategory(COLUMNS_HOME);
  }, [category, onSelectCategory]);
  useEffect(() => {
    last.current[area.id] = category;
  }, [area.id, category]);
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

  const unreadAreas = useMemo(() => {
    const unread = props.whatsNew.unreadPages;
    return new Set<ColumnsAreaId>(COLUMNS_AREAS.filter((item) => columnsLeaves(item).some((leaf) => leaf.pages.some((page) => unread.has(page)))).map((item) => item.id));
  }, [props.whatsNew.unreadPages]);

  const closeSearch = () => {
    setQuery("");
    setFinding(false);
  };
  const go = (page: SettingsCategory) => {
    closeSearch();
    setStep("detail");
    onSelectCategory(page);
  };
  const chooseArea = (next: ColumnsArea) => {
    closeSearch();
    setStep(mode === "narrow" ? "list" : "detail");
    if (next.id === area.id) return;
    const remembered = last.current[next.id];
    const target = remembered && usable(remembered) ? remembered : firstAreaPage(next, usable);
    if (target) onSelectCategory(target);
  };
  const chooseLeaf = (leaf: ColumnsLeaf) => {
    const target = leaf.pages.includes(category) ? category : firstOpenPage(leaf, usable);
    if (target) go(target);
  };
  const title = place ? text.columns.leaves[place.leaf.id] : extra?.label ?? props.pageTitle;
  const pages = place ? place.leaf.pages : [category];
  const showList = !searching && (mode !== "narrow" || step === "list");
  const showDetail = !searching && (mode !== "narrow" || step === "detail");

  return (
    <div className="cols" ref={root} data-mode={mode} data-step={step} data-tauri-drag-region>
      {props.windowControls}
      {props.devBar}
      <ColumnsRail
        areas={COLUMNS_AREAS}
        active={searching ? null : area.id}
        compact={compact}
        query={query}
        changedCount={builtin.changedCount}
        unreadAreas={unreadAreas}
        onQuery={setQuery}
        onArea={chooseArea}
        onChanged={() => go("changed")}
        onOpenSearch={() => setFinding(true)}
      />
      <div className="cols-main">
        {compact && (finding || searching) ? (
          <label className="cols-search cols-search--bar">
            <Search size={14} aria-hidden="true" />
            <input
              autoFocus
              data-settings-search
              value={query}
              placeholder={s.categories.search.placeholder}
              aria-label={s.categories.search.placeholder}
              onChange={(event) => setQuery(event.currentTarget.value)}
              onKeyDown={(event) => {
                if (event.key !== "Escape" || isImeKey(event)) return;
                event.stopPropagation();
                event.preventDefault();
                closeSearch();
              }}
            />
            <button type="button" aria-label={s.categories.search.clear} onClick={closeSearch}>
              <X size={12} aria-hidden="true" />
            </button>
          </label>
        ) : null}
        <div className="cols-panes">
          {searching ? <ColumnsResults hits={hits} onOpen={(page, rowTitle) => { closeSearch(); setStep("detail"); onFocusRow(page, rowTitle); }} /> : null}
          {showList ? (
            <ColumnsList
              area={area}
              activeLeaf={place?.leaf.id ?? null}
              activePage={category}
              extras={area.id === EXTRAS_AREA ? extras : []}
              switches={props.featureSwitches}
              usable={usable}
              off={(page) => builtin.hidden.has(page)}
              unread={props.whatsNew.unreadPages}
              onLeaf={chooseLeaf}
              onExtra={go}
            />
          ) : null}
          {showDetail ? (
            <section className="cols-detail" data-page={category}>
              <header className="cols-detail__head" data-tauri-drag-region>
                {mode === "narrow" ? (
                  <button className="cols-detail__back" type="button" aria-label={text.backToList} title={text.backToList} onClick={() => setStep("list")}>
                    <ArrowLeft size={17} strokeWidth={1.9} aria-hidden="true" />
                  </button>
                ) : null}
                <h1 className="settings-page__title" data-tauri-drag-region>{title}</h1>
                <div className="settings-page__actions">{props.titleAction}{props.layoutSwitch}</div>
              </header>
              <div className="cols-detail__scroll" ref={scroller}>
                <SettingsPageStack pages={pages} active={category} scroller={scroller} onSelect={onSelectCategory} />
              </div>
            </section>
          ) : null}
        </div>
      </div>
    </div>
  );
}
