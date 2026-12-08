import { useEffect, useRef, type RefObject } from "react";
import { BEAUTIFY_BACKGROUNDS, BEAUTIFY_RATIOS, MAX_PADDING, MAX_RADIUS, backgroundCss, beautifyLayout, type BeautifyStyle } from "../../features/screenshot/beautify";
import type { PixelRect } from "../../features/screenshot/selection";
import { useTranslation } from "../../i18n";
import "./BeautifyPanel.css";

const PREVIEW = { width: 220, height: 124 };

export function BeautifyPanel({ style, onChange, picture, selection, windowShadow }: {
  style: BeautifyStyle;
  onChange: (style: BeautifyStyle) => void;
  picture: RefObject<HTMLCanvasElement | null>;
  selection: PixelRect;
  windowShadow: boolean;
}) {
  const t = useTranslation().screenshot.beautify;
  const thumb = useRef<HTMLCanvasElement>(null);
  const ratio = window.devicePixelRatio || 1;
  const content = { width: selection.width / ratio, height: selection.height / ratio };
  const padding = style.padding;
  const radius = windowShadow ? 0 : style.radius;
  const layout = beautifyLayout(content, { padding, ratio: style.ratio });
  const fit = Math.min(PREVIEW.width / layout.width, PREVIEW.height / layout.height);
  const set = (change: Partial<BeautifyStyle>) => onChange({ ...style, ...change });

  useEffect(() => {
    const source = picture.current;
    const target = thumb.current;
    const context = target?.getContext("2d");
    if (!source || !target || !context) return;
    target.width = Math.max(1, Math.round(content.width * fit * ratio));
    target.height = Math.max(1, Math.round(content.height * fit * ratio));
    context.drawImage(source, selection.x, selection.y, selection.width, selection.height, 0, 0, target.width, target.height);
  }, [picture, selection, content.width, content.height, fit, ratio]);

  return (
    <div className="screenshot-beautify" role="group" aria-label={t.title}>
      <div className="screenshot-beautify__preview" style={{ width: layout.width * fit, height: layout.height * fit, background: backgroundCss(style.background) }}>
        <canvas
          ref={thumb}
          className="screenshot-beautify__thumb"
          style={{
            left: layout.left * fit,
            top: layout.top * fit,
            width: content.width * fit,
            height: content.height * fit,
            borderRadius: radius * fit,
            boxShadow: style.shadow && !windowShadow ? `0 ${8 * fit}px ${24 * fit}px rgb(0 0 0 / 35%)` : "none",
          }}
        />
      </div>
      <div className="screenshot-beautify__controls">
        <label className="screenshot-beautify__row">
          <input type="checkbox" checked={style.enabled} onChange={(event) => set({ enabled: event.target.checked })} />
          {t.enabled}
        </label>
        <div className="screenshot-beautify__row" role="radiogroup" aria-label={t.background}>
          {BEAUTIFY_BACKGROUNDS.map((background) => (
            <button
              key={background}
              type="button"
              role="radio"
              aria-checked={style.background === background}
              aria-label={t.backgrounds[background]}
              title={t.backgrounds[background]}
              className={`screenshot-beautify__swatch${style.background === background ? " screenshot-beautify__swatch--active" : ""}`}
              style={{ background: backgroundCss(background) }}
              onClick={() => set({ background })}
            />
          ))}
        </div>
        <label className="screenshot-beautify__row">
          <span className="screenshot-beautify__name">{t.padding}</span>
          <input type="range" aria-label={t.padding} aria-valuenow={style.padding} min={0} max={MAX_PADDING} step={4} value={style.padding} onChange={(event) => set({ padding: Number(event.target.value) })} />
          <span className="screenshot-beautify__value">{style.padding}</span>
        </label>
        <label className="screenshot-beautify__row">
          <span className="screenshot-beautify__name">{t.radius}</span>
          <input type="range" aria-label={t.radius} aria-valuenow={style.radius} min={0} max={MAX_RADIUS} step={2} value={style.radius} disabled={windowShadow} onChange={(event) => set({ radius: Number(event.target.value) })} />
          <span className="screenshot-beautify__value">{style.radius}</span>
        </label>
        <div className="screenshot-beautify__row">
          <label className="screenshot-beautify__check">
            <input type="checkbox" checked={style.shadow} disabled={windowShadow} onChange={(event) => set({ shadow: event.target.checked })} />
            {t.shadow}
          </label>
          <span className="screenshot-beautify__name">{t.ratio}</span>
          <span className="screenshot-beautify__ratios" role="radiogroup" aria-label={t.ratio}>
            {BEAUTIFY_RATIOS.map((choice) => (
              <button key={choice} type="button" role="radio" aria-checked={style.ratio === choice} className={`screenshot-beautify__ratio${style.ratio === choice ? " screenshot-beautify__ratio--active" : ""}`} onClick={() => set({ ratio: choice })}>
                {choice === "free" ? t.free : choice}
              </button>
            ))}
          </span>
        </div>
        {windowShadow && <div className="screenshot-beautify__note">{t.windowShadowNote}</div>}
      </div>
    </div>
  );
}
