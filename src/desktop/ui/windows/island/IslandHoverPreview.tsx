import { useEffect, useState, type ComponentType, type CSSProperties, type WheelEvent } from "react";
import { Bot, Calendar, Clock, ListTodo, Mail, Music, Pause, Play, Puzzle, SkipForward, Timer } from "lucide-react";
import type { IslandHoverCardActionIcon } from "../../features/plugin-kernel/islandContributions";
import { runIslandAction, useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import { useLocale, useTranslation } from "../../i18n";
import type { IslandSettings } from "../../lib/settings/types";
import {
  buildPreviewCards,
  pickVisibleCards,
  PREVIEW_ROTATE_MS,
  type PreviewCard,
  type PreviewCardAction,
  type PreviewCardKind,
} from "./hoverPreview";
import type { HoverChipContextCard } from "./useHoverChipContext";
import type { IslandPage } from "./types";
import "./IslandHoverPreview.css";

const ICONS: Record<PreviewCardKind, ComponentType<{ size?: number | string; strokeWidth?: number | string }>> = {
  agent: Bot,
  meeting: Calendar,
  music: Music,
  unread: Mail,
  calendar: Calendar,
  todo: ListTodo,
  timer: Timer,
  plugin: Puzzle,
  clock: Clock,
};

function ActionGlyph({ icon }: { icon?: IslandHoverCardActionIcon }) {
  if (icon === "play") return <Play size={11} strokeWidth={2.2} />;
  if (icon === "pause") return <Pause size={11} strokeWidth={2.2} />;
  if (icon === "next") return <SkipForward size={11} strokeWidth={2.2} />;
  return null;
}

function ActionButton({ action }: { action: PreviewCardAction }) {
  const iconOnly = action.icon === "play" || action.icon === "pause" || action.icon === "next";
  return (
    <button
      type="button"
      className={`island-hover-preview__action${iconOnly ? " island-hover-preview__action--icon" : ""}`}
      aria-label={action.label}
      data-tooltip=""
      onClick={(event) => {
        event.stopPropagation();
        runIslandAction(action.id);
      }}
    >
      {iconOnly ? <ActionGlyph icon={action.icon} /> : action.label}
    </button>
  );
}

function PreviewCardView({
  card,
  compact,
  onOpen,
  tabs,
}: {
  card: HoverChipContextCard;
  compact: boolean;
  onOpen: (page: IslandPage) => void;
  tabs?: {
    cards: readonly PreviewCard[];
    activeIndex: number;
    ariaLabel: string;
    onSelect: (index: number) => void;
  };
}) {
  const Icon = card.customIcon ?? ICONS[card.kind];
  const hasActions = Boolean(card.action || card.secondaryAction);

  return (
    <div
      className={`island-hover-preview__card${compact ? " island-hover-preview__card--compact" : ""}`}
      data-urgent={card.urgent || undefined}
      data-kind={card.kind}
      data-contextual={card.contextual || undefined}
      onClick={(event) => {
        event.stopPropagation();
        onOpen(card.page);
      }}
    >
      <div key={card.id} className="island-hover-preview__content">
        {card.cover ? (
          <img
            className="island-hover-preview__cover"
            src={card.cover}
            alt=""
            draggable={false}
          />
        ) : (
          <span className="island-hover-preview__icon" aria-hidden="true">
            <Icon size={15} strokeWidth={1.8} />
          </span>
        )}
        <div className="island-hover-preview__body">
          <div className="island-hover-preview__heading">
            <span className="island-hover-preview__title">{card.title}</span>
            {card.badge && <span className="island-hover-preview__badge">{card.badge}</span>}
          </div>
          <span className="island-hover-preview__sub">{card.subtitle}</span>
        </div>
      </div>
      {hasActions && (
        <div className="island-hover-preview__actions" onClick={(event) => event.stopPropagation()}>
          {card.action && <ActionButton action={card.action} />}
          {!compact && card.secondaryAction && <ActionButton action={card.secondaryAction} />}
        </div>
      )}
      {tabs && tabs.cards.length > 1 && (
        <div
          className="island-hover-preview__dots"
          role="tablist"
          aria-label={tabs.ariaLabel}
          onClick={(event) => event.stopPropagation()}
        >
          {tabs.cards.map((item, dotIndex) => (
            <button
              key={item.id}
              type="button"
              role="tab"
              aria-selected={dotIndex === tabs.activeIndex}
              aria-label={item.title}
              data-tooltip=""
              className={`island-hover-preview__dot${dotIndex === tabs.activeIndex ? " island-hover-preview__dot--active" : ""}`}
              onClick={() => tabs.onSelect(dotIndex)}
            >
              <span className="island-hover-preview__dot-pill" aria-hidden="true" />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function IslandHoverPreview({
  open,
  homePage,
  settings,
  contextualCard,
  onPauseAutoExpandChange,
  onOpenPage,
  onExpand,
  onClose,
}: {
  open: boolean;
  homePage: IslandPage;
  settings: Pick<
    IslandSettings,
    "previewAutoExpandMs" | "previewSources" | "previewEmptyAction" | "previewLayout" | "previewRotate"
  >;
  contextualCard: HoverChipContextCard | null;
  onPauseAutoExpandChange?: (paused: boolean) => void;
  onOpenPage: (page: IslandPage) => void;
  onExpand: () => void;
  onClose: () => void;
}) {
  const {
    previewAutoExpandMs: autoExpandMs,
    previewSources: sources,
    previewEmptyAction: emptyAction,
    previewLayout: layout,
    previewRotate: rotate,
  } = settings;
  const t = useTranslation();
  const { locale } = useLocale();
  const contributed = useIslandContributed();
  const [index, setIndex] = useState(0);
  const [cardHovered, setCardHovered] = useState(false);
  const [now, setNow] = useState(() => new Date());

  const labels: Record<PreviewCardKind, string> = {
    agent: t.island.sideDock.pageNames.agents,
    meeting: t.island.calendar,
    music: t.island.music,
    unread: t.island.sideDock.pageNames.qq,
    calendar: t.island.calendar,
    todo: t.island.todoList,
    timer: t.island.timer,
    plugin: t.island.hoverPreview,
    clock: t.island.appName,
  };

  const allCards = buildPreviewCards(contributed.lines, {
    homePage,
    now,
    locale,
    labels,
    hoverCards: contributed.hoverCards,
    sources,
    emptyAction,
    todaySummaryText: t.island.hoverPreviewCard.todaySummary,
    musicPlayback: contributed.playback ? { playing: true } : null,
    playPauseLabel: t.island.hoverPreviewCard.pause,
  });

  const visibleCards = contextualCard ? [contextualCard] : pickVisibleCards(allCards, layout);
  const isDual = !contextualCard && layout === "dual" && visibleCards.length > 1;
  const safeIndex = index % Math.max(1, visibleCards.length);
  const shownCards = isDual ? visibleCards.slice(0, 2) : visibleCards.length > 0 ? [visibleCards[safeIndex]] : [];

  useEffect(() => {
    if (!open) {
      setCardHovered(false);
      onPauseAutoExpandChange?.(false);
      return;
    }
    setNow(new Date());
    const timer = window.setInterval(() => setNow(new Date()), 30_000);
    return () => window.clearInterval(timer);
  }, [open, onPauseAutoExpandChange]);

  useEffect(() => {
    if (!open || !rotate || isDual || contextualCard !== null || cardHovered || visibleCards.length <= 1) return;
    const timer = window.setInterval(() => {
      setIndex((currentIndex) => (currentIndex + 1) % visibleCards.length);
    }, PREVIEW_ROTATE_MS);
    return () => window.clearInterval(timer);
  }, [cardHovered, contextualCard, isDual, open, rotate, visibleCards.length]);

  useEffect(() => {
    onPauseAutoExpandChange?.(open && (cardHovered || contextualCard !== null));
  }, [cardHovered, contextualCard, onPauseAutoExpandChange, open]);

  const handleOpen = (page: IslandPage) => {
    onClose();
    onOpenPage(page);
  };

  const handleWheel = (event: WheelEvent<HTMLDivElement>) => {
    const horizontal = Math.abs(event.deltaX) > Math.abs(event.deltaY) || event.shiftKey;
    if (horizontal && !isDual && visibleCards.length > 1) {
      const delta = Math.abs(event.deltaX) >= 4 ? event.deltaX : event.deltaY;
      if (Math.abs(delta) < 4) return;
      event.preventDefault();
      event.stopPropagation();
      setIndex((currentIndex) => (currentIndex + (delta > 0 ? 1 : -1) + visibleCards.length) % visibleCards.length);
      return;
    }
    if (Math.abs(event.deltaY) < 4) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.deltaY > 0) {
      onClose();
      onExpand();
    } else {
      onClose();
    }
  };

  const showProgress = open && autoExpandMs > 0 && !cardHovered && contextualCard === null;

  return (
    <div
      className={`island-hover-preview${isDual ? " island-hover-preview--dual" : ""}`}
      role="region"
      aria-label={t.island.hoverPreview}
      aria-hidden={!open}
      onWheel={handleWheel}
      onPointerEnter={() => setCardHovered(true)}
      onPointerLeave={() => setCardHovered(false)}
    >
      <div className="island-hover-preview__grid">
        {shownCards.map((card, cardIndex) => (
          <PreviewCardView
            key={isDual ? card.id : "single"}
            card={card}
            compact={isDual}
            onOpen={handleOpen}
            tabs={!isDual && cardIndex === 0 && visibleCards.length > 1
              ? {
                  cards: visibleCards,
                  activeIndex: safeIndex,
                  ariaLabel: t.island.hoverPreview,
                  onSelect: setIndex,
                }
              : undefined}
          />
        ))}
      </div>
      {showProgress && (
        <span
          className="island-hover-preview__progress"
          style={{ "--preview-progress-ms": `${autoExpandMs}ms` } as CSSProperties}
          aria-hidden="true"
        />
      )}
    </div>
  );
}
