import { useState } from "react";
import { useTranslation } from "../../../i18n";
import { SONG_OFFSET_STEP_MS } from "./songOffsets";

type Scope = "song" | "source";

export function LyricsOffsetControl({
  offsetMs,
  onChange,
  sourceOffsetMs = 0,
  sourceName = null,
  onSourceChange,
}: {
  offsetMs: number;
  onChange: (ms: number) => void;
  sourceOffsetMs?: number;
  sourceName?: string | null;
  onSourceChange?: (ms: number) => void;
}) {
  const text = useTranslation().music.lyricsOffset;
  const [scope, setScope] = useState<Scope>("song");
  const canSource = Boolean(onSourceChange);
  const activeScope: Scope = canSource ? scope : "song";
  const valueMs = activeScope === "source" ? sourceOffsetMs : offsetMs;
  const apply = activeScope === "source" ? onSourceChange! : onChange;
  const seconds = valueMs / 1000;
  const groupLabel = activeScope === "source" ? text.sourceLabel(sourceName) : text.label;
  return (
    <span className="lyrics-offset" role="group" aria-label={groupLabel}>
      {canSource && (
        <button
          type="button"
          className={`lyrics-offset__scope${activeScope === "source" ? " lyrics-offset__scope--source" : ""}${sourceOffsetMs !== 0 ? " lyrics-offset__scope--saved" : ""}`}
          data-scope={activeScope}
          aria-pressed={activeScope === "source"}
          aria-label={activeScope === "source" ? text.switchToSong : text.switchToSource(sourceName)}
          title={activeScope === "source" ? text.switchToSong : text.switchToSource(sourceName)}
          onClick={() => setScope(activeScope === "song" ? "source" : "song")}
        >
          {activeScope === "source" ? text.scopeSource : text.scopeSong}
        </button>
      )}
      <button type="button" className="lyrics-offset__step" aria-label={text.earlier} onClick={() => apply(valueMs - SONG_OFFSET_STEP_MS)}>
        −
      </button>
      <button
        type="button"
        className="lyrics-offset__value"
        aria-label={text.reset(seconds)}
        disabled={valueMs === 0}
        onClick={() => apply(0)}
      >
        {valueMs === 0 ? "0s" : `${seconds > 0 ? "+" : ""}${seconds}s`}
      </button>
      <button type="button" className="lyrics-offset__step" aria-label={text.later} onClick={() => apply(valueMs + SONG_OFFSET_STEP_MS)}>
        +
      </button>
    </span>
  );
}
