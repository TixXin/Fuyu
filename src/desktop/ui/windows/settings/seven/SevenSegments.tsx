import { useTranslation } from "../../../i18n";
import type { SettingsCategory } from "../categories";
import { sevenSegmentPages, type SevenSegment } from "./sevenNav";
import type { SevenExtraPage } from "./SevenResults";

export function SevenSegments({
  entryLabel,
  segments,
  extras,
  activeSegmentId,
  activeExtraId,
  unread,
  onSelectSegment,
  onSelectExtra,
}: {
  entryLabel: string;
  segments: readonly SevenSegment[];
  extras: readonly SevenExtraPage[];
  activeSegmentId: string | null;
  activeExtraId: string | null;
  unread: ReadonlySet<string>;
  onSelectSegment: (segment: SevenSegment) => void;
  onSelectExtra: (page: SettingsCategory) => void;
}) {
  const s = useTranslation().settings;
  const text = s.layoutNav;
  return (
    <nav className="seven-segments" aria-label={text.seven.segmentsOf(entryLabel)}>
      {segments.map((segment) => {
        const active = segment.id === activeSegmentId;
        const hasUnread = sevenSegmentPages(segment).some((page) => unread.has(page));
        return (
          <button
            key={segment.id}
            className={`seven-segments__item${active ? " seven-segments__item--active" : ""}`}
            type="button"
            data-segment={segment.id}
            aria-current={active ? "true" : undefined}
            onClick={() => onSelectSegment(segment)}
          >
            <span>{text.seven.segments[segment.id]}</span>
            {hasUnread ? <i className="seven-segments__dot" aria-label={s.categories.whatsNew.badge} /> : null}
          </button>
        );
      })}
      {extras.map((item) => {
        const active = item.id === activeExtraId;
        const hasUnread = unread.has(item.id);
        return (
          <button
            key={item.id}
            className={`seven-segments__item${active ? " seven-segments__item--active" : ""}`}
            type="button"
            data-segment={item.id}
            aria-current={active ? "true" : undefined}
            onClick={() => onSelectExtra(item.id)}
          >
            <span>{item.label}</span>
            {hasUnread ? <i className="seven-segments__dot" aria-label={s.categories.whatsNew.badge} /> : null}
          </button>
        );
      })}
    </nav>
  );
}
