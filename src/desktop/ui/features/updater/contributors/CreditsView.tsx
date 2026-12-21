import { useEffect, useRef, useState } from "react";
import { Bot, Pause, Play, RotateCcw, Sparkles } from "lucide-react";
import appIcon from "../../../../../../docs/assets/logo/app-icon.svg";
import { useLocale, useTranslation } from "../../../i18n";
import { useReducedMotion } from "../../../lib/theme/useReducedMotion";
import { useOpenInBrowser } from "../useOpenInBrowser";
import { ContributorAvatar, ContributorsCta, pickLocalized } from "./ContributorsShared";
import { githubProfileUrl } from "./contributorsData.ts";
import type { CodeContributor, ContributorsDataset } from "./types.ts";
import "./CreditsView.css";

const BASE_SPEED_PX_PER_SEC = 32;

function personStat(
  person: CodeContributor,
  stats: ReturnType<typeof useTranslation>["settings"]["contributors"]["stats"],
): string {
  if (person.commits > 0 && person.issues > 0) return stats.commitsAndIssues(person.commits, person.issues);
  if (person.commits > 0) return stats.commits(person.commits);
  if (person.issues > 0) return stats.issues(person.issues);
  return "";
}

export function CreditsView({ dataset }: { dataset: ContributorsDataset }) {
  const { locale } = useLocale();
  const text = useTranslation().settings.contributors;
  const reducedMotion = useReducedMotion();
  const { onClick: onOpenLink } = useOpenInBrowser();

  const viewportRef = useRef<HTMLDivElement | null>(null);
  const [paused, setPaused] = useState(false);
  const [speed, setSpeed] = useState<1 | 1.7>(1);
  const [hovering, setHovering] = useState(false);
  const [finished, setFinished] = useState(false);
  const [wheelHolding, setWheelHolding] = useState(false);

  const pausedRef = useRef(paused);
  const speedRef = useRef(speed);
  const hoveringRef = useRef(hovering);
  const finishedRef = useRef(finished);
  const wheelUntilRef = useRef(0);
  const scrollFloatRef = useRef(0);

  pausedRef.current = paused;
  speedRef.current = speed;
  hoveringRef.current = hovering;
  finishedRef.current = finished;

  useEffect(() => {
    if (reducedMotion) return;
    let rafId = 0;
    let lastTs = 0;
    const tick = (ts: number) => {
      const vp = viewportRef.current;
      if (!vp) return;
      if (!lastTs) lastTs = ts;
      const dt = Math.min(48, ts - lastTs);
      lastTs = ts;
      const maxScroll = Math.max(0, vp.scrollHeight - vp.clientHeight);
      if (wheelUntilRef.current > 0 && ts >= wheelUntilRef.current) {
        wheelUntilRef.current = 0;
        scrollFloatRef.current = vp.scrollTop;
        setWheelHolding(false);
      }
      const canRun = !pausedRef.current && !hoveringRef.current && ts >= wheelUntilRef.current && !finishedRef.current;
      if (canRun && maxScroll > 0) {
        scrollFloatRef.current += (dt / 1000) * BASE_SPEED_PX_PER_SEC * speedRef.current;
        if (scrollFloatRef.current >= maxScroll) {
          scrollFloatRef.current = maxScroll;
          vp.scrollTop = maxScroll;
          finishedRef.current = true;
          setFinished(true);
        } else {
          vp.scrollTop = scrollFloatRef.current;
        }
      }
      rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  }, [reducedMotion]);

  const holdWheel = (ms: number) => {
    wheelUntilRef.current = performance.now() + ms;
    if (viewportRef.current) scrollFloatRef.current = viewportRef.current.scrollTop;
    setWheelHolding(true);
    setFinished(false);
  };

  const togglePlay = () => {
    if (finished) {
      if (viewportRef.current) viewportRef.current.scrollTop = 0;
      scrollFloatRef.current = 0;
      setFinished(false);
      setPaused(false);
      return;
    }
    if (viewportRef.current) scrollFloatRef.current = viewportRef.current.scrollTop;
    setPaused((prev) => !prev);
  };

  const replay = () => {
    if (viewportRef.current) viewportRef.current.scrollTop = 0;
    scrollFloatRef.current = 0;
    wheelUntilRef.current = 0;
    setWheelHolding(false);
    setFinished(false);
    setPaused(false);
  };

  const toFinale = () => {
    const vp = viewportRef.current;
    if (!vp) return;
    const maxScroll = Math.max(0, vp.scrollHeight - vp.clientHeight);
    vp.scrollTop = maxScroll;
    scrollFloatRef.current = maxScroll;
    setFinished(true);
  };

  const origin = dataset.codeContributors.filter((p) => p.tier === "origin");
  const maintainers = dataset.codeContributors.filter((p) => p.tier === "maintainer");
  const core = dataset.codeContributors.filter((p) => p.tier === "core");
  const coders = dataset.codeContributors.filter((p) => p.tier === "code");
  const communityText = pickLocalized(dataset.community, locale);

  const isStatusPaused = reducedMotion || finished || paused || hovering || wheelHolding;
  const statusLabel = reducedMotion
    ? text.credits.reduced
    : finished
      ? text.credits.finished
      : paused
        ? text.credits.pausedManual
        : hovering || wheelHolding
          ? text.credits.pausedHover
          : text.credits.scrolling;

  const renderPerson = (person: CodeContributor, variant: "lead" | "code") => {
    const desc = pickLocalized(person.summary, locale);
    const stat = personStat(person, text.stats);
    return (
      <a
        key={person.id}
        className={`contrib-credits__person contrib-credits__person--${variant}`}
        href={githubProfileUrl(person.login)}
        target="_blank"
        rel="noopener noreferrer"
        onClick={onOpenLink}
      >
        <span className="contrib-credits__person-top">
          <ContributorAvatar name={person.login} avatarFile={person.avatar} size={variant === "lead" ? 38 : 30} />
          <span className="contrib-credits__person-name">{person.login}</span>
        </span>
        {desc && <span className="contrib-credits__person-meta">{desc}</span>}
        {stat && <span className="contrib-credits__person-stat">{stat}</span>}
      </a>
    );
  };

  return (
    <div className="contrib-credits" data-reduced-motion={reducedMotion ? "true" : "false"}>
      <div className="contrib-credits__bar">
        <div className="contrib-credits__status">
          <span className={`contrib-credits__dot${isStatusPaused ? " contrib-credits__dot--paused" : ""}`} aria-hidden="true" />
          <span>{statusLabel}</span>
        </div>
        <div className="contrib-credits__controls">
          {!reducedMotion && (
            <>
              <button type="button" className="contrib-mini-btn" onClick={togglePlay}>
                {paused || finished ? <Play size={13} strokeWidth={2} aria-hidden="true" /> : <Pause size={13} strokeWidth={2} aria-hidden="true" />}
                <span>{paused || finished ? text.credits.play : text.credits.pause}</span>
              </button>
              <button
                type="button"
                className={`contrib-mini-btn${speed > 1 ? " contrib-mini-btn--active" : ""}`}
                aria-label={text.credits.speedLabel(speed === 1 ? "1×" : "1.7×")}
                onClick={() => setSpeed((prev) => (prev === 1 ? 1.7 : 1))}
              >
                {speed === 1 ? "1×" : "1.7×"}
              </button>
              <button type="button" className="contrib-mini-btn" onClick={replay}>
                <RotateCcw size={13} strokeWidth={2} aria-hidden="true" />
                <span>{text.credits.replay}</span>
              </button>
            </>
          )}
          <button type="button" className="contrib-mini-btn" onClick={toFinale}>
            <Sparkles size={13} strokeWidth={1.9} aria-hidden="true" />
            <span>{text.credits.toFinale}</span>
          </button>
        </div>
      </div>

      <div className="contrib-credits__stage">
        <div
          ref={viewportRef}
          className="contrib-credits__viewport"
          onMouseEnter={() => setHovering(true)}
          onMouseLeave={() => {
            setHovering(false);
            if (viewportRef.current) scrollFloatRef.current = viewportRef.current.scrollTop;
          }}
          onWheel={() => holdWheel(1800)}
          onTouchStart={() => holdWheel(2400)}
        >
          <div className="contrib-credits__roll">
            <div className="contrib-credits__opening">
              <img src={appIcon} alt="" aria-hidden="true" width={52} height={52} draggable={false} />
              <div className="contrib-credits__eyebrow">{text.credits.eyebrow}</div>
              <div className="contrib-credits__title">{text.credits.openingTitle}</div>
              <div className="contrib-credits__sub">{text.credits.openingSub}</div>
            </div>

            {origin.length > 0 && (
              <div className="contrib-credits__block">
                <div className="contrib-credits__role">{text.credits.secOrigin}</div>
                <div className="contrib-credits__cast">{origin.map((p) => renderPerson(p, "lead"))}</div>
              </div>
            )}

            {maintainers.length > 0 && (
              <div className="contrib-credits__block">
                <div className="contrib-credits__role">{text.credits.secMaintainer}</div>
                <div className="contrib-credits__cast">{maintainers.map((p) => renderPerson(p, "lead"))}</div>
              </div>
            )}

            {core.length > 0 && (
              <div className="contrib-credits__block">
                <div className="contrib-credits__role">{text.credits.secCore}</div>
                <div className="contrib-credits__cast">{core.map((p) => renderPerson(p, "lead"))}</div>
              </div>
            )}

            {coders.length > 0 && (
              <div className="contrib-credits__block">
                <div className="contrib-credits__role">{text.credits.secCode}</div>
                <div className="contrib-credits__cast">{coders.map((p) => renderPerson(p, "code"))}</div>
              </div>
            )}

            {dataset.reporters.length > 0 && (
              <div className="contrib-credits__block">
                <div className="contrib-credits__role">{text.credits.secFeedback}</div>
                <div className="contrib-credits__grid">
                  {dataset.reporters.map((reporter) => (
                    <a
                      key={reporter.id}
                      className={`contrib-credits__mini${reporter.issues >= 2 ? " contrib-credits__mini--featured" : ""}`}
                      href={githubProfileUrl(reporter.login)}
                      target="_blank"
                      rel="noopener noreferrer"
                      onClick={onOpenLink}
                    >
                      <ContributorAvatar name={reporter.login} avatarFile={reporter.avatar} size={20} />
                      <span>{reporter.login}</span>
                    </a>
                  ))}
                </div>
              </div>
            )}

            {dataset.groupMembers.length > 0 && (
              <div className="contrib-credits__block" data-credits-group="group-members">
                <div className="contrib-credits__role">{text.credits.secGroup}</div>
                <div className="contrib-credits__grid">
                  {dataset.groupMembers.map((member) => (
                    <div
                      key={member.id}
                      className={`contrib-credits__mini${member.feedback >= 3 ? " contrib-credits__mini--featured" : ""}`}
                    >
                      <ContributorAvatar name={member.name} avatarFile={member.avatar} size={20} />
                      <span>{member.name}</span>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {communityText && (
              <div className="contrib-credits__block">
                <div className="contrib-credits__role">{text.credits.secCommunity}</div>
                <p className="contrib-credits__quote">{communityText}</p>
              </div>
            )}

            {dataset.bots.length > 0 && (
              <div className="contrib-credits__block">
                <div className="contrib-credits__role">{text.credits.secBots}</div>
                <div className="contrib-credits__bots">
                  {dataset.bots.map((bot) => (
                    <a
                      key={bot.id}
                      className="contrib-credits__bot-row"
                      href={bot.url}
                      target="_blank"
                      rel="noopener noreferrer"
                      onClick={onOpenLink}
                    >
                      <Bot size={14} strokeWidth={1.9} aria-hidden="true" />
                      <strong>{bot.name}</strong>
                      <span>— {pickLocalized(bot.desc, locale)}</span>
                    </a>
                  ))}
                </div>
              </div>
            )}

            <div className="contrib-credits__finale">
              <img src={appIcon} alt="" aria-hidden="true" width={56} height={56} draggable={false} />
              <div className="contrib-credits__finale-thanks">{text.credits.finaleThanks}</div>
              <div className="contrib-credits__finale-sub">{text.credits.finaleSub}</div>
              <div className="contrib-credits__finale-stats">
                {text.credits.finaleStats(dataset.stats.stars, dataset.stats.forks, dataset.stats.officialPlugins)}
              </div>
              <div className="contrib-credits__finale-cta">
                <div className="contrib-credits__finale-prompt">{text.actions.ctaTitle}</div>
                <ContributorsCta compact />
              </div>
            </div>
          </div>
        </div>
      </div>

      <p className="contrib-colophon">{text.colophon(dataset.generatedAt)}</p>
    </div>
  );
}
