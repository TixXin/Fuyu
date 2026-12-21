export type ContributorsViewId = "isles" | "credits" | "tideline" | "wall";

export const CONTRIBUTORS_VIEWS: readonly ContributorsViewId[] = ["isles", "credits", "tideline", "wall"];

export interface LocalizedText {
  "zh-CN": string;
  en: string;
}

export type ContributionType = "code" | "design" | "docs" | "plugin" | "test" | "feedback" | "i18n";

export const CONTRIBUTION_TYPES: readonly ContributionType[] = ["code", "design", "docs", "plugin", "test", "feedback", "i18n"];

export type ContributorTier = "origin" | "maintainer" | "core" | "code";

export interface CodeContributor {
  id: string;
  login: string;
  tier: ContributorTier;
  commits: number;
  issues: number;
  firstDate: string;
  avatar: string | null;
  role?: LocalizedText;
  summary?: LocalizedText;
  types: ContributionType[];
}

export interface IssueReporter {
  id: string;
  login: string;
  issues: number;
  firstDate: string;
  avatar: string | null;
  summary?: LocalizedText;
  types: ContributionType[];
}

export interface GroupMember {
  id: string;
  name: string;
  feedback: number;
  firstDate: string;
  avatar: string | null;
}

export interface ContributorMilestone {
  id: string;
  date: string;
  tone: "origin" | "normal" | "accent";
  title: LocalizedText;
  desc: LocalizedText;
  peopleIds?: string[];
  showReporters?: boolean;
  showCommunityAndBots?: boolean;
}

export interface ContributorBot {
  id: string;
  name: string;
  role: LocalizedText;
  desc: LocalizedText;
  url: string;
}

export interface ContributorsStats {
  stars: number;
  forks: number;
  officialPlugins: number;
  totalCommits: number;
  totalIssues: number;
}

export interface ContributorsDataset {
  version: 1;
  generatedAt: string;
  stats: ContributorsStats;
  codeContributors: CodeContributor[];
  reporters: IssueReporter[];
  groupMembers: GroupMember[];
  milestones: ContributorMilestone[];
  bots: ContributorBot[];
  community: LocalizedText;
}

export type IsleKind = "origin" | "maintainer" | "core" | "code" | "reporter" | "group";

export interface IsleNode {
  id: string;
  name: string;
  kind: IsleKind;
  tierLevel: 0 | 1 | 2 | 3;
  commits: number;
  issues: number;
  feedback: number;
  firstDate: string;
  avatar: string | null;
  role?: LocalizedText;
  summary?: LocalizedText;
  githubUrl: string | null;
  showLabel: boolean;
  xPct: number;
  xPx: number;
  yPx: number;
  size: number;
  halfW: number;
  halfH: number;
  durationSec: number;
  delaySec: number;
}

export interface IsleLayout {
  widthPx: number;
  heightPx: number;
  nodes: IsleNode[];
  originPos: { xPct: number; yPx: number } | null;
  maintainerPos: { xPct: number; yPx: number } | null;
}
