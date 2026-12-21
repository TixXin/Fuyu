import {
  CONTRIBUTION_TYPES,
  type CodeContributor,
  type ContributionType,
  type ContributorBot,
  type ContributorMilestone,
  type ContributorsDataset,
  type ContributorsStats,
  type ContributorTier,
  type GroupMember,
  type IssueReporter,
  type LocalizedText,
} from "./types.ts";

const VALID_TYPES = new Set<string>(CONTRIBUTION_TYPES);
const VALID_TIERS = new Set<string>(["origin", "maintainer", "core", "code"]);
const VALID_TONES = new Set<string>(["origin", "normal", "accent"]);
const SAFE_AVATAR_FILE = /^[a-zA-Z0-9._-]+\.(png|jpg|jpeg|webp)$/;

export const AVATAR_PALETTE_COUNT = 7;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function asString(value: unknown): string {
  return typeof value === "string" ? value.trim() : "";
}

function asNonNegativeInt(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? Math.floor(value) : 0;
}

function normalizeLocalized(value: unknown): LocalizedText | undefined {
  if (!isRecord(value)) return undefined;
  const zh = asString(value["zh-CN"]);
  const en = asString(value.en);
  if (!zh && !en) return undefined;
  return { "zh-CN": zh || en, en: en || zh };
}

function normalizeAvatar(value: unknown): string | null {
  const file = asString(value);
  return file && SAFE_AVATAR_FILE.test(file) ? file : null;
}

function normalizeTypes(value: unknown, fallback: ContributionType): ContributionType[] {
  if (!Array.isArray(value)) return [fallback];
  const out: ContributionType[] = [];
  for (const item of value) {
    if (typeof item === "string" && VALID_TYPES.has(item) && !out.includes(item as ContributionType)) {
      out.push(item as ContributionType);
    }
  }
  return out.length > 0 ? out : [fallback];
}

function normalizeSafeUrl(value: unknown): string | null {
  const raw = asString(value);
  if (!raw.startsWith("https://")) return null;
  return raw;
}

function normalizeCodeContributors(value: unknown): CodeContributor[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const out: CodeContributor[] = [];
  for (const item of value) {
    if (!isRecord(item)) continue;
    const login = asString(item.login);
    if (!login) continue;
    const key = login.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    const id = asString(item.id) || login;
    const rawTier = asString(item.tier);
    const tier: ContributorTier = VALID_TIERS.has(rawTier) ? (rawTier as ContributorTier) : "code";
    const role = normalizeLocalized(item.role);
    const summary = normalizeLocalized(item.summary);
    out.push({
      id,
      login,
      tier,
      commits: asNonNegativeInt(item.commits),
      issues: asNonNegativeInt(item.issues),
      firstDate: asString(item.firstDate),
      avatar: normalizeAvatar(item.avatar),
      ...(role ? { role } : {}),
      ...(summary ? { summary } : {}),
      types: normalizeTypes(item.types, "code"),
    });
  }
  return out;
}

function normalizeReporters(value: unknown, codeLogins: ReadonlySet<string>): IssueReporter[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const out: IssueReporter[] = [];
  for (const item of value) {
    if (!isRecord(item)) continue;
    const login = asString(item.login);
    if (!login) continue;
    const key = login.toLowerCase();
    if (seen.has(key) || codeLogins.has(key)) continue;
    seen.add(key);
    const id = asString(item.id) || login;
    const summary = normalizeLocalized(item.summary);
    out.push({
      id,
      login,
      issues: Math.max(1, asNonNegativeInt(item.issues)),
      firstDate: asString(item.firstDate),
      avatar: normalizeAvatar(item.avatar),
      ...(summary ? { summary } : {}),
      types: normalizeTypes(item.types, "feedback"),
    });
  }
  return out;
}

function normalizeGroupMembers(value: unknown): GroupMember[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const out: GroupMember[] = [];
  for (const item of value) {
    if (!isRecord(item)) continue;
    const id = asString(item.id);
    const name = asString(item.name);
    if (!id || !name || seen.has(id)) continue;
    seen.add(id);
    out.push({
      id,
      name,
      feedback: Math.max(1, asNonNegativeInt(item.feedback)),
      firstDate: asString(item.firstDate),
      avatar: normalizeAvatar(item.avatar),
    });
  }
  return out;
}

function normalizeMilestones(value: unknown): ContributorMilestone[] {
  if (!Array.isArray(value)) return [];
  const out: ContributorMilestone[] = [];
  for (const item of value) {
    if (!isRecord(item)) continue;
    const id = asString(item.id);
    const date = asString(item.date);
    const title = normalizeLocalized(item.title);
    const desc = normalizeLocalized(item.desc);
    if (!id || !date || !title || !desc) continue;
    const rawTone = asString(item.tone);
    const tone = VALID_TONES.has(rawTone) ? (rawTone as ContributorMilestone["tone"]) : "normal";
    const peopleIds = Array.isArray(item.peopleIds)
      ? item.peopleIds.map(asString).filter(Boolean)
      : undefined;
    out.push({
      id,
      date,
      tone,
      title,
      desc,
      ...(peopleIds && peopleIds.length > 0 ? { peopleIds } : {}),
      ...(item.showReporters === true ? { showReporters: true } : {}),
      ...(item.showCommunityAndBots === true ? { showCommunityAndBots: true } : {}),
    });
  }
  return out;
}

function normalizeBots(value: unknown): ContributorBot[] {
  if (!Array.isArray(value)) return [];
  const out: ContributorBot[] = [];
  for (const item of value) {
    if (!isRecord(item)) continue;
    const id = asString(item.id);
    const name = asString(item.name);
    const role = normalizeLocalized(item.role);
    const desc = normalizeLocalized(item.desc);
    const url = normalizeSafeUrl(item.url);
    if (!id || !name || !role || !desc || !url) continue;
    out.push({ id, name, role, desc, url });
  }
  return out;
}

function normalizeStats(value: unknown, code: readonly CodeContributor[], reporters: readonly IssueReporter[]): ContributorsStats {
  const fallbackCommits = code.reduce((sum, item) => sum + item.commits, 0);
  const fallbackIssues = code.reduce((sum, item) => sum + item.issues, 0) + reporters.reduce((sum, item) => sum + item.issues, 0);
  if (!isRecord(value)) {
    return { stars: 0, forks: 0, officialPlugins: 0, totalCommits: fallbackCommits, totalIssues: fallbackIssues };
  }
  return {
    stars: asNonNegativeInt(value.stars),
    forks: asNonNegativeInt(value.forks),
    officialPlugins: asNonNegativeInt(value.officialPlugins),
    totalCommits: asNonNegativeInt(value.totalCommits) || fallbackCommits,
    totalIssues: asNonNegativeInt(value.totalIssues) || fallbackIssues,
  };
}

export function normalizeContributorsDataset(raw: unknown): ContributorsDataset {
  if (!isRecord(raw)) {
    return {
      version: 1,
      generatedAt: "",
      stats: { stars: 0, forks: 0, officialPlugins: 0, totalCommits: 0, totalIssues: 0 },
      codeContributors: [],
      reporters: [],
      groupMembers: [],
      milestones: [],
      bots: [],
      community: { "zh-CN": "", en: "" },
    };
  }
  const codeContributors = normalizeCodeContributors(raw.codeContributors);
  const codeLogins = new Set(codeContributors.map((item) => item.login.toLowerCase()));
  const reporters = normalizeReporters(raw.reporters, codeLogins);
  const groupMembers = normalizeGroupMembers(raw.groupMembers);
  const community = normalizeLocalized(raw.community) ?? { "zh-CN": "", en: "" };
  return {
    version: 1,
    generatedAt: asString(raw.generatedAt),
    stats: normalizeStats(raw.stats, codeContributors, reporters),
    codeContributors,
    reporters,
    groupMembers,
    milestones: normalizeMilestones(raw.milestones),
    bots: normalizeBots(raw.bots),
    community,
  };
}

export function hashName(value: string): number {
  let hash = 0;
  for (let i = 0; i < value.length; i += 1) {
    hash = (hash * 31 + value.charCodeAt(i)) >>> 0;
  }
  return hash;
}

export function avatarPaletteIndex(name: string): number {
  return hashName(name) % AVATAR_PALETTE_COUNT;
}

export function nameInitials(name: string): string {
  const trimmed = name.trim();
  if (!trimmed) return "?";
  const latin = trimmed.replace(/[^a-zA-Z0-9]/g, "");
  if (latin.length > 0) {
    const caps = trimmed.match(/[A-Z]/g);
    if (caps && caps.length >= 2) return (caps[0] + caps[1]).toUpperCase();
    return latin.slice(0, 2).toUpperCase();
  }
  return [...trimmed].slice(0, 2).join("");
}

export function githubProfileUrl(login: string): string {
  return `https://github.com/${encodeURIComponent(login)}`;
}

export function feedbackBreakdown(dataset: ContributorsDataset): {
  communityIssues: number;
  groupFeedback: number;
  total: number;
} {
  const communityIssues = dataset.stats.totalIssues;
  const groupFeedback = dataset.groupMembers.reduce((sum, item) => sum + item.feedback, 0);
  return { communityIssues, groupFeedback, total: communityIssues + groupFeedback };
}
