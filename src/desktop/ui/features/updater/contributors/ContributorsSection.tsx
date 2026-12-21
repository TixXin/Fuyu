import { useMemo, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { Compass, Film, LayoutGrid, Waves } from "lucide-react";
import { useTranslation } from "../../../i18n";
import rawContributors from "./data/contributors.json";
import { normalizeContributorsDataset } from "./contributorsData.ts";
import { cycleContributorsView, loadContributorsView, saveContributorsView } from "./storage.ts";
import { CONTRIBUTORS_VIEWS, type ContributorsDataset, type ContributorsViewId } from "./types.ts";
import { CreditsView } from "./CreditsView";
import { IslesView } from "./IslesView";
import { TidelineView } from "./TidelineView";
import { WallView } from "./WallView";
import "./ContributorsSection.css";

const VIEW_ICONS: Record<ContributorsViewId, typeof Compass> = {
  isles: Compass,
  credits: Film,
  tideline: Waves,
  wall: LayoutGrid,
};

const BUNDLED_DATASET = normalizeContributorsDataset(rawContributors);

export function ContributorsSection({ dataset }: { dataset?: ContributorsDataset } = {}) {
  const text = useTranslation().settings.contributors;
  const resolved = useMemo(() => dataset ?? BUNDLED_DATASET, [dataset]);
  const [view, setView] = useState<ContributorsViewId>(loadContributorsView);

  const selectView = (next: ContributorsViewId) => {
    setView(next);
    saveContributorsView(next);
  };

  const onKeyDown = (event: ReactKeyboardEvent<HTMLElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    const target = event.target as HTMLElement | null;
    if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable)) return;
    event.preventDefault();
    const delta = event.key === "ArrowRight" ? 1 : -1;
    selectView(cycleContributorsView(view, delta));
  };

  return (
    <section
      className="settings-group contrib-page"
      data-contributors-view={view}
      tabIndex={-1}
      aria-label={text.heading}
      onKeyDown={onKeyDown}
    >
      <header className="contrib-topbar">
        <div className="contrib-topbar__heading">
          <h2 className="contrib-topbar__title">{text.heading}</h2>
          <p className="contrib-topbar__sub">{text.subtitle}</p>
        </div>
        <div className="contrib-switcher" role="tablist" aria-label={text.viewSwitchLabel}>
          {CONTRIBUTORS_VIEWS.map((id) => {
            const Icon = VIEW_ICONS[id];
            const active = view === id;
            const label = text.views[id];
            return (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={active}
                aria-label={label}
                title={label}
                data-view={id}
                className={`contrib-switcher__btn${active ? " contrib-switcher__btn--active" : ""}`}
                onClick={() => selectView(id)}
              >
                <Icon size={14} strokeWidth={1.9} aria-hidden="true" />
                <span className="contrib-switcher__label">{label}</span>
              </button>
            );
          })}
        </div>
      </header>

      <div className="contrib-stage" role="tabpanel" data-active-view={view}>
        {view === "isles" && <IslesView dataset={resolved} />}
        {view === "credits" && <CreditsView dataset={resolved} />}
        {view === "tideline" && <TidelineView dataset={resolved} />}
        {view === "wall" && <WallView dataset={resolved} />}
      </div>
    </section>
  );
}
