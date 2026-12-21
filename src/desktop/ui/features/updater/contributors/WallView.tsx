import { useMemo, useState } from "react";
import { useLocale, useTranslation } from "../../../i18n";
import { useOpenInBrowser } from "../useOpenInBrowser";
import { BotPills, ContributionTypeIcon, ContributorAvatar, ContributorsCta, pickLocalized } from "./ContributorsShared";
import { feedbackBreakdown, githubProfileUrl } from "./contributorsData.ts";
import { CONTRIBUTION_TYPES, type CodeContributor, type ContributionType, type ContributorsDataset } from "./types.ts";
import "./WallView.css";

type WallFilter = "all" | ContributionType;

const FILTER_IDS: readonly WallFilter[] = ["all", ...CONTRIBUTION_TYPES];

function personStat(
  person: CodeContributor,
  stats: ReturnType<typeof useTranslation>["settings"]["contributors"]["stats"],
): string {
  if (person.commits > 0 && person.issues > 0) return stats.commitsAndIssues(person.commits, person.issues);
  if (person.commits > 0) return stats.commits(person.commits);
  if (person.issues > 0) return stats.issues(person.issues);
  return "";
}

export function WallView({ dataset }: { dataset: ContributorsDataset }) {
  const { locale } = useLocale();
  const text = useTranslation().settings.contributors;
  const { onClick: onOpenLink } = useOpenInBrowser();
  const [filter, setFilter] = useState<WallFilter>("all");

  const filterCounts = useMemo(() => {
    const counts = new Map<WallFilter, number>();
    const total = dataset.codeContributors.length + dataset.reporters.length + dataset.groupMembers.length;
    counts.set("all", total);
    for (const type of CONTRIBUTION_TYPES) {
      const codeCount = dataset.codeContributors.filter((item) => item.types.includes(type)).length;
      const repCount = dataset.reporters.filter((item) => item.types.includes(type)).length;
      const groupCount = type === "feedback" ? dataset.groupMembers.length : 0;
      counts.set(type, codeCount + repCount + groupCount);
    }
    return counts;
  }, [dataset]);

  const heroes = useMemo(
    () => dataset.codeContributors.filter((p) => (p.tier === "origin" || p.tier === "maintainer") && (filter === "all" || p.types.includes(filter))),
    [dataset.codeContributors, filter],
  );
  const coreAndCode = useMemo(
    () => dataset.codeContributors.filter((p) => (p.tier === "core" || p.tier === "code") && (filter === "all" || p.types.includes(filter))),
    [dataset.codeContributors, filter],
  );
  const matchedReporters = useMemo(
    () => dataset.reporters.filter((r) => filter === "all" || r.types.includes(filter)),
    [dataset.reporters, filter],
  );
  const featuredReporters = useMemo(
    () => matchedReporters.filter((r) => r.issues >= 2),
    [matchedReporters],
  );
  const otherReporters = useMemo(
    () => matchedReporters.filter((r) => r.issues < 2),
    [matchedReporters],
  );
  const showGroupMembers = (filter === "all" || filter === "feedback") && dataset.groupMembers.length > 0;
  const showCommunity = filter === "all" || filter === "feedback";
  const showBots = filter === "all" || filter === "code";
  const communityText = pickLocalized(dataset.community, locale);
  const totalPeople = dataset.codeContributors.length + dataset.reporters.length + dataset.groupMembers.length;
  const feedbackStats = useMemo(() => feedbackBreakdown(dataset), [dataset]);
  const hasAny = heroes.length > 0 || coreAndCode.length > 0 || matchedReporters.length > 0 || showGroupMembers;

  const renderTags = (types: readonly ContributionType[]) => (
    <div className="contrib-wall__tags">
      {types.map((type) => (
        <span key={type} className="contrib-wall__tag">
          <ContributionTypeIcon type={type} size={11} />
          <span>{text.wall.filters[type]}</span>
        </span>
      ))}
    </div>
  );

  return (
    <div className="contrib-wall">
      <section className="contrib-wall__stats">
        <div className="contrib-stat-tile">
          <div className="contrib-stat-tile__val">{totalPeople}</div>
          <div className="contrib-stat-tile__label">{text.wall.statPeople}</div>
          <div className="contrib-stat-tile__sub">
            {text.wall.statPeopleSub(dataset.codeContributors.length, dataset.reporters.length, dataset.groupMembers.length)}
          </div>
        </div>
        <div className="contrib-stat-tile">
          <div className="contrib-stat-tile__val">{dataset.stats.totalCommits.toLocaleString()}</div>
          <div className="contrib-stat-tile__label">{text.wall.statCommits}</div>
          <div className="contrib-stat-tile__sub">{text.wall.statCommitsSub}</div>
        </div>
        <div className="contrib-stat-tile" data-stat-tile="feedback">
          <div className="contrib-stat-tile__val">{feedbackStats.total.toLocaleString()}</div>
          <div className="contrib-stat-tile__label">{text.wall.statIssues}</div>
          <div className="contrib-stat-tile__sub">
            {text.wall.statIssuesSub(feedbackStats.communityIssues, feedbackStats.groupFeedback)}
          </div>
        </div>
        <div className="contrib-stat-tile">
          <div className="contrib-stat-tile__val">{dataset.stats.stars.toLocaleString()}</div>
          <div className="contrib-stat-tile__label">{text.wall.statStars}</div>
          <div className="contrib-stat-tile__sub">
            {text.wall.statStarsSub(dataset.stats.forks, dataset.stats.officialPlugins)}
          </div>
        </div>
      </section>

      <nav className="contrib-wall__filters" aria-label={text.wall.filterLabel}>
        {FILTER_IDS.map((id) => {
          const active = filter === id;
          return (
            <button
              key={id}
              type="button"
              data-wall-filter={id}
              aria-pressed={active}
              className={`contrib-filter-pill${active ? " contrib-filter-pill--active" : ""}`}
              onClick={() => setFilter(id)}
            >
              <ContributionTypeIcon type={id} size={13} />
              <span>{text.wall.filters[id]}</span>
              <span className="contrib-filter-pill__num">{filterCounts.get(id) ?? 0}</span>
            </button>
          );
        })}
      </nav>

      {!hasAny && <div className="contrib-wall__empty">{text.wall.empty}</div>}

      {heroes.length > 0 && (
        <section className="contrib-bento-group">
          <div className="contrib-bento-label">{text.wall.secOriginMaintainer}</div>
          <div className="contrib-bento-heroes">
            {heroes.map((person) => {
              const isOrigin = person.tier === "origin";
              const desc = pickLocalized(person.summary, locale);
              const role = person.role
                ? pickLocalized(person.role, locale)
                : isOrigin
                  ? text.roles.origin
                  : text.roles.maintainer;
              return (
                <a
                  key={person.id}
                  className={`contrib-bento-card ${isOrigin ? "contrib-bento-card--origin" : "contrib-bento-card--maintainer"}`}
                  href={githubProfileUrl(person.login)}
                  target="_blank"
                  rel="noopener noreferrer"
                  onClick={onOpenLink}
                >
                  <div className="contrib-bento-card__top">
                    <ContributorAvatar name={person.login} avatarFile={person.avatar} size={46} />
                    <div className="contrib-bento-card__meta">
                      <div className="contrib-bento-card__name-row">
                        <span className="contrib-bento-card__name">{person.login}</span>
                        <span className={`contrib-role-chip${isOrigin ? " contrib-role-chip--origin" : ""}`}>{role}</span>
                      </div>
                      <div className="contrib-bento-card__stat">{personStat(person, text.stats)}</div>
                    </div>
                  </div>
                  {desc && <div className="contrib-bento-card__desc">{desc}</div>}
                  {renderTags(person.types)}
                </a>
              );
            })}
          </div>
        </section>
      )}

      {coreAndCode.length > 0 && (
        <section className="contrib-bento-group">
          <div className="contrib-bento-label">{text.wall.secCoreAndCode}</div>
          <div className="contrib-bento-med">
            {coreAndCode.map((person) => {
              const isCore = person.tier === "core";
              const desc = pickLocalized(person.summary, locale);
              const role = person.role ? pickLocalized(person.role, locale) : text.roles.core;
              return (
                <a
                  key={person.id}
                  className={`contrib-bento-card ${isCore ? "contrib-bento-card--core contrib-bento-card--span2" : "contrib-bento-card--med"}`}
                  href={githubProfileUrl(person.login)}
                  target="_blank"
                  rel="noopener noreferrer"
                  onClick={onOpenLink}
                >
                  <div className="contrib-bento-card__top">
                    <ContributorAvatar name={person.login} avatarFile={person.avatar} size={isCore ? 42 : 34} />
                    <div className="contrib-bento-card__meta">
                      <div className="contrib-bento-card__name-row">
                        <span className="contrib-bento-card__name">{person.login}</span>
                        {isCore && <span className="contrib-role-chip contrib-role-chip--core">{role}</span>}
                      </div>
                      <div className="contrib-bento-card__stat">{personStat(person, text.stats)}</div>
                    </div>
                  </div>
                  {desc && <div className="contrib-bento-card__desc">{desc}</div>}
                  {renderTags(person.types)}
                </a>
              );
            })}
          </div>
        </section>
      )}

      {matchedReporters.length > 0 && (
        <section className="contrib-bento-group">
          <div className="contrib-bento-label">{text.wall.secFeedback}</div>
          {featuredReporters.length > 0 && (
            <div className="contrib-bento-small">
              {featuredReporters.map((reporter) => {
                const desc = pickLocalized(reporter.summary, locale);
                return (
                  <a
                    key={reporter.id}
                    className="contrib-mini-card"
                    href={githubProfileUrl(reporter.login)}
                    target="_blank"
                    rel="noopener noreferrer"
                    onClick={onOpenLink}
                  >
                    <ContributorAvatar name={reporter.login} avatarFile={reporter.avatar} size={30} />
                    <div className="contrib-mini-card__body">
                      <div className="contrib-mini-card__top">
                        <span className="contrib-mini-card__name">{reporter.login}</span>
                        <span className="contrib-mini-card__count">{text.stats.issues(reporter.issues)}</span>
                      </div>
                      {desc && <div className="contrib-mini-card__note">{desc}</div>}
                      {!desc && reporter.firstDate && (
                        <div className="contrib-mini-card__note">{text.stats.firstSeen(reporter.firstDate)}</div>
                      )}
                    </div>
                  </a>
                );
              })}
            </div>
          )}
          {otherReporters.length > 0 && (
            <div className="contrib-wall__more-box">
              <div className="contrib-wall__more-label">{text.wall.secMoreFeedback}</div>
              <div className="contrib-wall__shoal">
                {otherReporters.map((reporter) => (
                  <a
                    key={reporter.id}
                    className="contrib-wall-chip"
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
            </div>
          )}
        </section>
      )}

      {showGroupMembers && (
        <section className="contrib-bento-group" data-wall-group="group-members">
          <div className="contrib-bento-label">{text.wall.secGroupMembers}</div>
          <div className="contrib-bento-small">
            {dataset.groupMembers.map((member) => (
              <div key={member.id} className="contrib-mini-card contrib-mini-card--group">
                <ContributorAvatar name={member.name} avatarFile={member.avatar} size={30} />
                <div className="contrib-mini-card__body">
                  <div className="contrib-mini-card__top">
                    <span className="contrib-mini-card__name">{member.name}</span>
                    <span className="contrib-mini-card__count contrib-mini-card__count--group">
                      {text.stats.feedback(member.feedback)}
                    </span>
                  </div>
                  {member.firstDate && (
                    <div className="contrib-mini-card__note">{text.stats.firstSeen(member.firstDate)}</div>
                  )}
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      {((showCommunity && communityText) || (showBots && dataset.bots.length > 0)) && (
        <section className="contrib-bento-group">
          <div className="contrib-bento-label">{text.wall.secCommunityBots}</div>
          <div className="contrib-community-wave">
            {showCommunity && communityText && (
              <div className="contrib-community-wave__text">{communityText}</div>
            )}
            {showBots && <BotPills bots={dataset.bots} showRole />}
          </div>
        </section>
      )}

      <ContributorsCta />
      <p className="contrib-colophon">{text.colophon(dataset.generatedAt)}</p>
    </div>
  );
}
