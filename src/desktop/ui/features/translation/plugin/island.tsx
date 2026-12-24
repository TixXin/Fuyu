import { lazy } from "react";
import { Languages } from "lucide-react";
import { pageIconComponent } from "../../../components/island-widget/pageIcons";
import { useTranslation } from "../../../i18n";
import { defineSlot, type IslandHeaderMeta, type IslandPageMeta } from "../../plugin-kernel/slots";
import { islandPage } from "./page.ts";
import { OWNER } from "./owner.ts";

const TranslationPanel = lazy(() => import("../TranslationPanel").then((m) => ({ default: m.TranslationPanel })));

type TranslationPageProps = { mode: string; onOpenSettings: (section: "aiServices") => void };

const pageSlot = defineSlot<TranslationPageProps, IslandPageMeta<Readonly<Record<string, unknown>>>>("island.page/v1");

function TranslationPage({ mode, onOpenSettings }: TranslationPageProps) {
  return <TranslationPanel isOpen={mode === "expanded"} onOpenSettings={() => onOpenSettings("aiServices")} />;
}

type HeaderContext = {
  page: string;
  features: { translation: boolean; pageLayout?: { icons?: Readonly<Record<string, string>> } };
  withShortcut: (label: string, target: "translation") => string;
  onOpenTranslator: (() => void) | null;
  isPageShown: (target: "translation") => boolean;
};

const headerSlot = defineSlot<HeaderContext, IslandHeaderMeta<HeaderContext>>("island.header/v1");

function TranslateButton({ page, features, withShortcut, onOpenTranslator }: HeaderContext) {
  const t = useTranslation();
  const Icon = pageIconComponent(features.pageLayout?.icons?.translation, Languages) ?? Languages;
  return (
    <button
      className={`icon-button island-translate-button${page === "translation" ? " island-translate-button--active" : ""}`}
      type="button"
      aria-label={features.translation ? withShortcut(t.translator.title, "translation") : t.translator.title}
      aria-pressed={features.translation ? page === "translation" : undefined}
      onClick={(event) => {
        event.stopPropagation();
        onOpenTranslator?.();
      }}
    >
      <Icon size={16} strokeWidth={1.5} absoluteStrokeWidth />
    </button>
  );
}

pageSlot.add({ ...islandPage, component: TranslationPage }, OWNER);
headerSlot.add({ id: "translator", order: 30, enabled: ({ onOpenTranslator, features, isPageShown }) => Boolean(onOpenTranslator) && (!features.translation || isPageShown("translation")), component: TranslateButton }, OWNER);
