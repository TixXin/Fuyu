import { useEffect, useMemo, useRef, useState } from "react";
import appIcon from "../../../../../../docs/assets/logo/app-icon.svg";
import { useLocale, useTranslation } from "../../../i18n";
import { useReducedMotion } from "../../../lib/theme/useReducedMotion";
import { useOpenInBrowser } from "../useOpenInBrowser";
import { BotPills, ContributorAvatar, ContributorsCta, pickLocalized } from "./ContributorsShared";
import { githubProfileUrl } from "./contributorsData.ts";
import type { CodeContributor, ContributorsDataset } from "./types.ts";
import "./TidelineView.css";

function personMetric(
  person: CodeContributor,
  stats: ReturnType<typeof useTranslation>["settings"]["contributors"]["stats"],
): string {
  if (person.commits > 0 && person.issues > 0) return stats.commitsAndIssues(person.commits, person.issues);
  if (person.commits > 0) return stats.commits(person.commits);
  if (person.issues > 0) return stats.issues(person.issues);
  return "";
}

export function TidelineView({ dataset }: { dataset: ContributorsDataset }) {
  const { locale } = useLocale();
  const text = useTranslation().settings.contributors;
  const reducedMotion = useReducedMotion();
  const { onClick: onOpenLink } = useOpenInBrowser();
  const trackRef = useRef<HTMLDivElement | null>(null);
  const [visibleIds, setVisibleIds] = useState<ReadonlySet<string>>(
    () => new Set(dataset.milestones.slice(0, 2).map((m) => m.id)),
  );

  useEffect(() => {
    const track = trackRef.current;
    if (!track || reducedMotion || typeof IntersectionObserver === "undefined") {
      setVisibleIds(new Set([...dataset.milestones.map((m) => m.id), "future"]));
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        const revealed: string[] = [];
        for (const entry of entries) {
          if (!entry.isIntersecting) continue;
          const id = entry.target.getAttribute("data-tide-id");
          if (id) revealed.push(id);
          observer.unobserve(entry.target);
        }
        if (revealed.length > 0) {
          setVisibleIds((prev) => {
            const next = new Set(prev);
            for (const id of revealed) next.add(id);
            return next;
          });
        }
      },
      { threshold: 0.1 },
    );
    const items = track.querySelectorAll<HTMLElement>("[data-tide-id]");
    items.forEach((el) => observer.observe(el));
    return () => observer.disconnect();
  }, [dataset.milestones, reducedMotion]);

  const peopleById = useMemo(
    () => new Map(dataset.codeContributors.map((item) => [item.id, item])),
    [dataset.codeContributors],
  );
  const featuredReporters = useMemo(
    () => dataset.reporters.filter((item) => item.issues >= 2),
    [dataset.reporters],
  );
  const otherReporters = useMemo(
    () => dataset.reporters.filter((item) => item.issues < 2),
    [dataset.reporters],
  );

  const totalPeople = dataset.codeContributors.length + dataset.reporters.length + dataset.groupMembers.length;
  const chips = text.tideline.chips(dataset.milestones.length, totalPeople);
  const communityText = pickLocalized(dataset.community, locale);

  return (
    <div className="contrib-tideline" data-reduced-motion={reducedMotion ? "true" : "false"}>
      <section className="contrib-tideline__hero">
        <div className="contrib-tideline__kicker">
          <img src={appIcon} alt="" aria-hidden="true" width={20} height={20} draggable={false} />
          <span>{text.tideline.kicker}</span>
        </div>
        <div className="contrib-tideline__story">
          {text.tideline.story(dataset.stats.stars, dataset.stats.officialPlugins)}
        </div>
        <div className="contrib-tideline__chips">
          {chips.map((chip) => (
            <span key={chip} className="contrib-tideline__chip">{chip}</span>
          ))}
        </div>
      </section>

      <div className="contrib-tideline__track" ref={trackRef}>
        <svg className="contrib-tideline__spine" viewBox="0 0 24 800" preserveAspectRatio="none" aria-hidden="true">
          <path
            d="M12 0 Q 20 50 12 100 T 12 200 T 12 300 T 12 400 T 12 500 T 12 600 T 12 700 T 12 800"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
          />
        </svg>

        {dataset.milestones.map((milestone) => {
          const shown = reducedMotion || visibleIds.has(milestone.id);
          const people = (milestone.peopleIds ?? [])
            .map((id) => peopleById.get(id))
            .filter((item): item is CodeContributor => Boolean(item));
          const toneCls = milestone.tone === "origin" ? " contrib-tide--origin" : "";
          return (
            <article
              key={milestone.id}
              data-tide-id={milestone.id}
              className={`contrib-tide${toneCls}${shown ? " contrib-tide--visible" : ""}`}
            >
              <span className="contrib-tide__dot" aria-hidden="true" />
              <div className="contrib-tide__head">
                <span className="contrib-tide__date">{milestone.date}</span>
                <h3 className="contrib-tide__title">{pickLocalized(milestone.title, locale)}</h3>
              </div>
              <div className="contrib-tide__desc">{pickLocalized(milestone.desc, locale)}</div>

              {people.length > 0 && (
                <div className={`contrib-tide__cards${people.length === 1 ? " contrib-tide__cards--single" : ""}`}>
                  {people.map((person) => {
                    const desc = pickLocalized(person.summary, locale);
                    const tone = person.tier === "origin"
                      ? " contrib-tide-person--origin"
                      : person.tier === "maintainer"
                        ? " contrib-tide-person--accent"
                        : "";
                    return (
                      <a
                        key={person.id}
                        className={`contrib-tide-person${tone}`}
                        href={githubProfileUrl(person.login)}
                        target="_blank"
                        rel="noopener noreferrer"
                        onClick={onOpenLink}
                      >
                        <ContributorAvatar name={person.login} avatarFile={person.avatar} size={38} />
                        <div className="contrib-tide-person__info">
                          <div className="contrib-tide-person__top">
                            <span className="contrib-tide-person__name">{person.login}</span>
                            <span className="contrib-tide-person__metric">{personMetric(person, text.stats)}</span>
                          </div>
                          {desc && <div className="contrib-tide-person__note">{desc}</div>}
                        </div>
                      </a>
                    );
                  })}
                </div>
              )}

              {milestone.showReporters && dataset.reporters.length > 0 && (
                <>
                  {featuredReporters.length > 0 && (
                    <div className="contrib-tide__cards">
                      {featuredReporters.map((reporter) => {
                        const desc = pickLocalized(reporter.summary, locale);
                        return (
                          <a
                            key={reporter.id}
                            className="contrib-tide-person"
                            href={githubProfileUrl(reporter.login)}
                            target="_blank"
                            rel="noopener noreferrer"
                            onClick={onOpenLink}
                          >
                            <ContributorAvatar name={reporter.login} avatarFile={reporter.avatar} size={34} />
                            <div className="contrib-tide-person__info">
                              <div className="contrib-tide-person__top">
                                <span className="contrib-tide-person__name">{reporter.login}</span>
                                <span className="contrib-tide-person__metric">{text.stats.issues(reporter.issues)}</span>
                              </div>
                              {desc && <div className="contrib-tide-person__note">{desc}</div>}
                              {!desc && reporter.firstDate && (
                                <div className="contrib-tide-person__date">{text.stats.firstSeen(reporter.firstDate)}</div>
                              )}
                            </div>
                          </a>
                        );
                      })}
                    </div>
                  )}
                  {otherReporters.length > 0 && (
                    <>
                      <div className="contrib-tide__sub-label">
                        {text.tideline.otherReportersLabel(otherReporters.length)}
                      </div>
                      <div className="contrib-tide__shoal">
                        {otherReporters.map((reporter) => (
                          <a
                            key={reporter.id}
                            className="contrib-tide-chip"
                            href={githubProfileUrl(reporter.login)}
                            target="_blank"
                            rel="noopener noreferrer"
                            onClick={onOpenLink}
                          >
                            <ContributorAvatar name={reporter.login} avatarFile={reporter.avatar} size={18} />
                            <span>{reporter.login}</span>
                          </a>
                        ))}
                      </div>
                    </>
                  )}
                </>
              )}

              {milestone.showCommunityAndBots && (
                <>
                  {dataset.groupMembers.length > 0 && (
                    <div className="contrib-tide__group-wrap" data-tideline-group="group-members">
                      <div className="contrib-tide__sub-label">
                        {text.tideline.groupMembersLabel(dataset.groupMembers.length)}
                      </div>
                      <div className="contrib-tide__shoal">
                        {dataset.groupMembers.map((member) => (
                          <span key={member.id} className="contrib-tide-chip contrib-tide-chip--group">
                            <ContributorAvatar name={member.name} avatarFile={member.avatar} size={20} />
                            <span>{member.name}</span>
                            {member.feedback > 1 && (
                              <span className="contrib-tide-chip__count">{member.feedback}</span>
                            )}
                          </span>
                        ))}
                      </div>
                    </div>
                  )}
                  {(communityText || dataset.bots.length > 0) && (
                    <div className="contrib-community-wave">
                      {communityText && <div className="contrib-community-wave__text">{communityText}</div>}
                      <BotPills bots={dataset.bots} />
                    </div>
                  )}
                </>
              )}
            </article>
          );
        })}

        <article
          data-tide-id="future"
          className={`contrib-tide contrib-tide--future${reducedMotion || visibleIds.has("future") ? " contrib-tide--visible" : ""}`}
        >
          <span className="contrib-tide__dot" aria-hidden="true" />
          <div className="contrib-tide__head">
            <span className="contrib-tide__date">{text.tideline.futureDate}</span>
            <h3 className="contrib-tide__title">{text.tideline.futureTitle}</h3>
          </div>
          <ContributorsCta />
        </article>
      </div>

      <p className="contrib-colophon">{text.colophon(dataset.generatedAt)}</p>
    </div>
  );
}
