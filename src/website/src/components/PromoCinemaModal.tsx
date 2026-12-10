import { useEffect, useState } from "react";
import { X, ExternalLink } from "lucide-react";
import { PROMO_FILMS, RELEASE_URLS, type Lang } from "../data/siteData";
import { sfx } from "../utils/sfx";

interface PromoCinemaModalProps {
  open: boolean;
  initialIndex: number;
  lang: Lang;
  onClose: () => void;
}

export function PromoCinemaModal({ open, initialIndex, lang, onClose }: PromoCinemaModalProps) {
  const zh = lang === "zh";
  const [filmIdx, setFilmIdx] = useState(initialIndex);

  useEffect(() => {
    setFilmIdx(initialIndex);
  }, [initialIndex]);

  if (!open) return null;
  const film = PROMO_FILMS[filmIdx] ?? PROMO_FILMS[0];
  const src = zh ? film.srcZh : film.srcEn;

  return (
    <div className="cinema-backdrop" role="dialog" aria-modal="true" onClick={onClose}>
      <div className="cinema-modal" onClick={(e) => e.stopPropagation()}>
        <div className="cinema-head">
          <div>
            <span className="cinema-kicker">{zh ? "真实前端渲染 · 官方实机影片" : "Official Real-UI Film"}</span>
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
            <X size={17} />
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
          <a href={RELEASE_URLS.github} target="_blank" rel="noreferrer" className="cinema-ext">
            GitHub <ExternalLink size={12} />
          </a>
        </div>
      </div>
    </div>
  );
}
