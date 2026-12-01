import { useState } from "react";
import { X, Film, ExternalLink } from "lucide-react";
import { PROMO_FILMS, RELEASE_URLS, type Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";

interface PromoCinemaModalProps {
  open: boolean;
  lang: Lang;
  onClose: () => void;
}

export function PromoCinemaModal({ open, lang, onClose }: PromoCinemaModalProps) {
  const zh = lang === "zh";
  const [filmIdx, setFilmIdx] = useState(0);

  if (!open) return null;
  const film = PROMO_FILMS[filmIdx];
  const src = zh ? film.srcZh : film.srcEn;

  return (
    <div
      className="cinema-backdrop"
      role="dialog"
      aria-modal="true"
      onClick={onClose}
    >
      <div className="cinema-modal glass-panel hud-corners" onClick={(e) => e.stopPropagation()}>
        <div className="cinema-head">
          <div className="cinema-title-wrap">
            <span className="mono panel-kicker"><Film size={12} /> OFFICIAL REAL-UI REEL</span>
            <h3>{zh ? film.titleZh : film.titleEn}</h3>
          </div>
          <button
            type="button"
            className="cinema-close"
            onClick={() => {
              sfx.collapse();
              onClose();
            }}
            aria-label="Close"
          >
            <X size={18} />
          </button>
        </div>

        <div className="cinema-tabs">
          {PROMO_FILMS.map((item, i) => (
            <button
              key={item.id}
              type="button"
              className={`cinema-tab-btn ${i === filmIdx ? "active" : ""}`}
              onClick={() => {
                sfx.click();
                setFilmIdx(i);
              }}
            >
              <span>{zh ? item.titleZh : item.titleEn}</span>
              <span className="mono">{item.duration}</span>
            </button>
          ))}
        </div>

        <div className="cinema-stage">
          <video key={src} src={src} controls autoPlay playsInline className="cinema-video" />
        </div>

        <div className="cinema-foot">
          <p>{zh ? film.descZh : film.descEn}</p>
          <a href={RELEASE_URLS.github} target="_blank" rel="noreferrer" className="mono cinema-ext">
            GitHub <ExternalLink size={12} />
          </a>
        </div>
      </div>
    </div>
  );
}
