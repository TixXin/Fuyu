import { Bot, Columns3, LayoutGrid, Palette, Play, Sparkles, Wrench, type LucideIcon } from "lucide-react";
import { useTranslation } from "../../i18n";
import type { DirectorSceneId } from "./directorScenes";
import type { ReleaseSectionTheme, ReleaseShowcaseSection } from "./releaseShowcase";

export const THEME_ICONS: Record<ReleaseSectionTheme, LucideIcon> = {
  jellyfish: Sparkles,
  agent: Bot,
  wing: Columns3,
  panel: LayoutGrid,
  appearance: Palette,
  fix: Wrench,
  general: Sparkles,
};

export function WhatsNewSections({
  sections,
  onDemoScene,
}: {
  sections: readonly ReleaseShowcaseSection[];
  onDemoScene?: (scene: DirectorSceneId) => void;
}) {
  const text = useTranslation().onboarding.whatsNew;
  return (
    <>
      {sections.map((section) => {
        const Icon = THEME_ICONS[section.theme];
        const featuredFirst = section.items.length >= 3 && section.items.length % 2 === 1;
        return (
          <section key={section.id} className={`whats-new__section whats-new__section--${section.theme}`}>
            <div className="whats-new__sec-head">
              <span className="whats-new__sec-title">
                <span className="whats-new__sec-icon" aria-hidden="true">
                  <Icon size={13} />
                </span>
                <span>{section.heading}</span>
                <span className="whats-new__sec-count">{section.items.length}</span>
              </span>
              {section.demoScene && onDemoScene && (
                <button
                  type="button"
                  className="whats-new__demo-btn"
                  data-whats-new-demo={section.demoScene}
                  onClick={() => onDemoScene(section.demoScene!)}
                >
                  <Play size={10} aria-hidden="true" />
                  {text.tryLive}
                </button>
              )}
            </div>
            <div className="whats-new__grid">
              {section.items.map((item, idx) => (
                <article
                  key={`${section.id}:${idx}`}
                  className={featuredFirst && idx === 0 ? "whats-new__card whats-new__card--featured" : "whats-new__card"}
                >
                  <span className="whats-new__card-bar" aria-hidden="true" />
                  {item.title && <h3 className="whats-new__card-title">{item.title}</h3>}
                  <p className="whats-new__card-detail">{item.detail}</p>
                </article>
              ))}
            </div>
          </section>
        );
      })}
    </>
  );
}
