import type { ContributionType, ContributorsViewId } from "../../../features/updater/contributors/types.ts";

export type SettingsContributorsText = {
  heading: string;
  subtitle: string;
  viewSwitchLabel: string;
  views: Record<ContributorsViewId, string>;
  roles: {
    origin: string;
    maintainer: string;
    leadShort: string;
    core: string;
    coreShort: string;
    code: string;
    reporter: string;
    group: string;
  };
  stats: {
    commits: (count: number) => string;
    issues: (count: number) => string;
    commitsAndIssues: (commits: number, issues: number) => string;
    feedback: (count: number) => string;
    firstSeen: (date: string) => string;
  };
  actions: {
    viewGithub: string;
    ctaTitle: string;
    ctaDesc: string;
    ctaContribute: string;
    ctaFeedback: string;
    openFailed: string;
  };
  colophon: (date: string) => string;
  isles: {
    title: string;
    sub: string;
    hint: string;
    seaLabel: string;
    countSummary: (total: number, code: number, reporters: number, group: number) => string;
    botsLabel: string;
    selectPerson: (name: string) => string;
  };
  credits: {
    scrolling: string;
    pausedHover: string;
    pausedManual: string;
    finished: string;
    reduced: string;
    play: string;
    pause: string;
    replay: string;
    toFinale: string;
    speedLabel: (speed: string) => string;
    eyebrow: string;
    openingTitle: string;
    openingSub: string;
    secOrigin: string;
    secMaintainer: string;
    secCore: string;
    secCode: string;
    secFeedback: string;
    secGroup: string;
    secCommunity: string;
    secBots: string;
    finaleThanks: string;
    finaleSub: string;
    finaleStats: (stars: number, forks: number, plugins: number) => string;
  };
  tideline: {
    kicker: string;
    story: (stars: number, plugins: number) => string;
    chips: (milestones: number, totalPeople: number) => readonly string[];
    otherReportersLabel: (count: number) => string;
    groupMembersLabel: (count: number) => string;
    futureDate: string;
    futureTitle: string;
  };
  wall: {
    statPeople: string;
    statPeopleSub: (code: number, reporters: number, group: number) => string;
    statCommits: string;
    statCommitsSub: string;
    statIssues: string;
    statIssuesSub: (issues: number, groupFeedback: number) => string;
    statStars: string;
    statStarsSub: (forks: number, plugins: number) => string;
    filterLabel: string;
    filters: Record<"all" | ContributionType, string>;
    secOriginMaintainer: string;
    secCoreAndCode: string;
    secFeedback: string;
    secMoreFeedback: string;
    secGroupMembers: string;
    secCommunityBots: string;
    empty: string;
  };
};

export const zhCN: SettingsContributorsText = {
  heading: "贡献者",
  subtitle: "致所有把想法、代码与耐心借给这座小岛的人",
  viewSwitchLabel: "切换贡献者视图",
  views: {
    isles: "浮屿群岛",
    credits: "片尾字幕",
    tideline: "潮汐时间线",
    wall: "致谢卡片墙",
  },
  roles: {
    origin: "起源",
    maintainer: "主创 / 维护者",
    leadShort: "主创",
    core: "核心协作者",
    coreShort: "核心",
    code: "代码贡献者",
    reporter: "反馈与测试",
    group: "微信群伙伴",
  },
  stats: {
    commits: (count) => `${count.toLocaleString()} 次提交`,
    issues: (count) => `${count} 个议题`,
    commitsAndIssues: (commits, issues) => `${commits.toLocaleString()} 次提交 · ${issues} 个议题`,
    feedback: (count) => `${count} 次群反馈`,
    firstSeen: (date) => `首次参与 ${date}`,
  },
  actions: {
    viewGithub: "查看 GitHub",
    ctaTitle: "你的名字也可以在这里",
    ctaDesc: "哪怕只是一条报错截图、一句翻译建议，或一个刚萌芽的插件想法。",
    ctaContribute: "参与贡献",
    ctaFeedback: "提个反馈",
    openFailed: "打开浏览器失败，请稍后重试。",
  },
  colophon: (date) => `${date ? `数据快照截至 ${date} · 随版本离线打包` : "随版本离线打包"} · 不想出现在这里？提个 issue 或在群里说一声，我们会移除`,
  isles: {
    title: "浮屿群岛",
    sub: "每一座漂浮的小岛，都让这片海面更亮一点",
    hint: "悬停或点击小岛查看详情",
    seaLabel: "浮屿贡献者群岛",
    countSummary: (total, code, reporters, group) =>
      group > 0
        ? `共 ${total} 座小岛 · ${code} 位代码 + ${reporters} 位议题 + ${group} 位群友`
        : `共 ${total} 座小岛 · ${code} 位代码 + ${reporters} 位议题`,
    botsLabel: "机器人伙伴",
    selectPerson: (name) => `查看 ${name}`,
  },
  credits: {
    scrolling: "缓缓滚动中 · 悬停暂停 · 支持滚轮拖动",
    pausedHover: "已暂停（悬停或手动浏览中）",
    pausedManual: "已暂停",
    finished: "已到达尾声 · 点击重播再看一遍",
    reduced: "已遵循「减少动画」· 静态排版模式",
    play: "继续",
    pause: "暂停",
    replay: "重播",
    toFinale: "跳至尾声",
    speedLabel: (speed) => `滚动速度 ${speed}`,
    eyebrow: "浮屿 · 特别鸣谢",
    openingTitle: "浮屿 Fuyu",
    openingSub: "致所有把想法、代码与耐心借给这座小岛的人",
    secOrigin: "起源 · ORIGIN",
    secMaintainer: "主创与维护 · CREATOR",
    secCore: "核心协作 · CORE COLLABORATOR",
    secCode: "代码贡献 · CODE CONTRIBUTORS",
    secFeedback: "反馈与测试 · FEEDBACK & TESTING",
    secGroup: "微信群伙伴 · GROUP MEMBERS",
    secCommunity: "社区致谢 · COMMUNITY",
    secBots: "机器人伙伴 · BOT COMPANIONS",
    finaleThanks: "谢谢你们",
    finaleSub: "以及微信群里每一位提过反馈的你",
    finaleStats: (stars, forks, plugins) => `2026.07 — NOW · ${stars} STARS · ${forks} FORKS · ${plugins} OFFICIAL PLUGINS`,
  },
  tideline: {
    kicker: "潮汐时间线 · 2026.07 — NOW",
    story: (stars, plugins) =>
      `从 2026 年 7 月的一行 fly-island 代码，到今天 ${stars} 颗星与 ${plugins} 个官方插件——每一阵潮水，都把新伙伴带上了浮屿。`,
    chips: (milestones, totalPeople) => ["2026-07-04 启航", `${milestones} 个里程碑`, `${totalPeople} 位贡献与反馈者`],
    otherReportersLabel: (count) => `以及另外 ${count} 位提交过反馈的伙伴`,
    groupMembersLabel: (count) => `微信群里留下声音的 ${count} 位伙伴`,
    futureDate: "下一阵潮水",
    futureTitle: "故事还在继续",
  },
  wall: {
    statPeople: "贡献与反馈者",
    statPeopleSub: (code, reporters, group) =>
      group > 0 ? `${code} 位代码 + ${reporters} 位议题 + ${group} 位群友` : `${code} 位代码 + ${reporters} 位议题 + 微信群`,
    statCommits: "累计提交",
    statCommitsSub: "自 2026-07-04 起",
    statIssues: "反馈与议题",
    statIssuesSub: (issues, groupFeedback) =>
      `${issues.toLocaleString()} 个社区议题 + ${groupFeedback.toLocaleString()} 条群反馈`,
    statStars: "GitHub 星标",
    statStarsSub: (forks, plugins) => `${forks} Forks · ${plugins} 个官方插件`,
    filterLabel: "按贡献类型筛选",
    filters: {
      all: "全部",
      code: "代码",
      design: "设计",
      docs: "文档",
      plugin: "插件",
      test: "测试",
      feedback: "反馈",
      i18n: "翻译",
    },
    secOriginMaintainer: "起源与主创",
    secCoreAndCode: "核心协作与代码贡献",
    secFeedback: "反馈与测试",
    secMoreFeedback: "更多提过反馈的伙伴",
    secGroupMembers: "微信群伙伴",
    secCommunityBots: "社区与机器人伙伴",
    empty: "这一类目前还没有署名记录，欢迎成为最早加入的伙伴。",
  },
};

export const en: SettingsContributorsText = {
  heading: "Contributors",
  subtitle: "To everyone who lent their ideas, code, and patience to this island",
  viewSwitchLabel: "Switch contributors view",
  views: {
    isles: "Floating Isles",
    credits: "End Credits",
    tideline: "Tideline",
    wall: "Thank-you Wall",
  },
  roles: {
    origin: "Origin",
    maintainer: "Creator & Maintainer",
    leadShort: "Lead",
    core: "Core Collaborator",
    coreShort: "Core",
    code: "Code Contributor",
    reporter: "Feedback & Testing",
    group: "Community Member",
  },
  stats: {
    commits: (count) => `${count.toLocaleString()} commits`,
    issues: (count) => `${count} ${count === 1 ? "issue" : "issues"}`,
    commitsAndIssues: (commits, issues) => `${commits.toLocaleString()} commits · ${issues} ${issues === 1 ? "issue" : "issues"}`,
    feedback: (count) => `${count} ${count === 1 ? "group report" : "group reports"}`,
    firstSeen: (date) => `Since ${date}`,
  },
  actions: {
    viewGithub: "GitHub Profile",
    ctaTitle: "Your name could be here",
    ctaDesc: "Whether it is a bug screenshot, a translation tweak, or a fresh plugin idea.",
    ctaContribute: "Contribute",
    ctaFeedback: "Share Feedback",
    openFailed: "Could not open the browser. Please try again.",
  },
  colophon: (date) => `${date ? `Snapshot as of ${date} · Bundled offline` : "Bundled offline"} · Rather not be listed? Open an issue or tell us in the group and we will remove you`,
  isles: {
    title: "Floating Isles",
    sub: "Every floating island adds a quiet glow to this sea",
    hint: "Hover or click an island to inspect",
    seaLabel: "Fuyu contributor archipelago",
    countSummary: (total, code, reporters, group) =>
      group > 0
        ? `${total} islands · ${code} code + ${reporters} issues + ${group} community`
        : `${total} islands · ${code} code + ${reporters} issues`,
    botsLabel: "Bot Companions",
    selectPerson: (name) => `Inspect ${name}`,
  },
  credits: {
    scrolling: "Auto-scrolling · Hover to pause · Scroll wheel supported",
    pausedHover: "Paused (hovering or scrolling)",
    pausedManual: "Paused",
    finished: "Reached the finale · Replay to watch again",
    reduced: "Reduced motion active · Static layout",
    play: "Resume",
    pause: "Pause",
    replay: "Replay",
    toFinale: "Jump to Finale",
    speedLabel: (speed) => `Scroll speed ${speed}`,
    eyebrow: "FUYU · SPECIAL THANKS",
    openingTitle: "Fuyu",
    openingSub: "To everyone who lent their code, ideas, and patience to this island",
    secOrigin: "ORIGIN",
    secMaintainer: "CREATOR & MAINTAINER",
    secCore: "CORE COLLABORATOR",
    secCode: "CODE CONTRIBUTORS",
    secFeedback: "FEEDBACK & TESTING",
    secGroup: "WECHAT COMMUNITY",
    secCommunity: "SPECIAL THANKS",
    secBots: "BOT COMPANIONS",
    finaleThanks: "Thank You",
    finaleSub: "And everyone in our WeChat community who shared feedback",
    finaleStats: (stars, forks, plugins) => `2026.07 — NOW · ${stars} STARS · ${forks} FORKS · ${plugins} OFFICIAL PLUGINS`,
  },
  tideline: {
    kicker: "TIDELINE · 2026.07 — NOW",
    story: (stars, plugins) =>
      `From a single line of fly-island code in July 2026 to ${stars} stars and ${plugins} official plugins — every tide brought new companions ashore.`,
    chips: (milestones, totalPeople) => ["Started 2026-07-04", `${milestones} Milestones`, `${totalPeople} Contributors & Reporters`],
    otherReportersLabel: (count) => `Plus ${count} more community reporters`,
    groupMembersLabel: (count) => `${count} WeChat community members who shared feedback`,
    futureDate: "Next Tide",
    futureTitle: "The Story Continues",
  },
  wall: {
    statPeople: "Contributors",
    statPeopleSub: (code, reporters, group) =>
      group > 0 ? `${code} code + ${reporters} issues + ${group} community` : `${code} code + ${reporters} issues + WeChat`,
    statCommits: "Total Commits",
    statCommitsSub: "Since 2026-07-04",
    statIssues: "Issues & Feedback",
    statIssuesSub: (issues, groupFeedback) =>
      `${issues.toLocaleString()} community issues + ${groupFeedback.toLocaleString()} group reports`,
    statStars: "GitHub Stars",
    statStarsSub: (forks, plugins) => `${forks} Forks · ${plugins} Official Plugins`,
    filterLabel: "Filter by contribution type",
    filters: {
      all: "All",
      code: "Code",
      design: "Design",
      docs: "Docs",
      plugin: "Plugins",
      test: "Testing",
      feedback: "Feedback",
      i18n: "Translation",
    },
    secOriginMaintainer: "Origin & Maintainer",
    secCoreAndCode: "Core & Code Contributors",
    secFeedback: "Feedback & Testing",
    secMoreFeedback: "More Community Reporters",
    secGroupMembers: "WeChat Community",
    secCommunityBots: "Community & Bot Companions",
    empty: "No credits in this category yet — you could be one of the very first.",
  },
};
