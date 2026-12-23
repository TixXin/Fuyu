export type SettingsGithubMirrorsText = {
  title: string;
  enabledLabel: string;
  enabledDescription: string;
  disabledDescription: string;
  strategyLabel: string;
  modeAuto: string;
  modeFixed: string;
  modeAutoHint: string;
  modeFixedHint: string;
  fixedSiteLabel: string;
  fixedSiteDescription: string;
  fixedSiteAriaLabel: string;
  sitesLabel: string;
  sitesSummary: (okCount: number, total: number) => string;
  sitesHintIdle: string;
  sitesHintProbed: (okCount: number, total: number) => string;
  sitesHintFixed: (site: string) => string;
  directName: string;
  primaryBadge: string;
  probe: string;
  probing: string;
  untested: string;
  latencyMs: (ms: number) => string;
  timeout: string;
  httpError: (status: number) => string;
  unreachable: string;
  footnote: string;
};

export const zhCN: SettingsGithubMirrorsText = {
  title: "GitHub 加速",
  enabledLabel: "启用 GitHub 加速",
  enabledDescription: "优先通过可用镜像加速 GitHub 下载，没动静或失败时换其他镜像和直连",
  disabledDescription: "已关闭镜像加速，仅直连 GitHub 下载",
  strategyLabel: "选站方式",
  modeAuto: "自动择优",
  modeFixed: "固定站点",
  modeAutoHint: "按最近一次测速的延迟自动排序，未测速时按内置顺序尝试",
  modeFixedHint: "优先使用指定站点，失败时仍按顺序回退到其余站点",
  fixedSiteLabel: "固定站点",
  fixedSiteDescription: "设为第一优先级，不可用时自动切到备选站点",
  fixedSiteAriaLabel: "选择固定的 GitHub 加速站点",
  sitesLabel: "站点状态与顺序",
  sitesSummary: (okCount, total) => `测速结果：${total} 个站点里 ${okCount} 个能用`,
  sitesHintIdle: "点击右上角「一键测速」可并发测试各站点延迟并自动排序",
  sitesHintProbed: (okCount, total) => `最近测速：${okCount}/${total} 个站点可用，下载按下方顺序尝试`,
  sitesHintFixed: (site) => `当前优先使用 ${site}，不可用时按下方顺序回退`,
  directName: "GitHub 直连",
  primaryBadge: "首选",
  probe: "一键测速",
  probing: "测速中…",
  untested: "未测速",
  latencyMs: (ms) => `${ms} ms`,
  timeout: "超时",
  httpError: (status) => `HTTP ${status}`,
  unreachable: "不可用",
  footnote: "统一应用于应用更新、插件市场和语音/OCR 模型。下载全程保留签名与 SHA-256 校验。自动择优时，一个源 2 秒没动静就同时再问下一个，最多 3 个，大文件一次只从一个源下载，太慢会换一个接着下；固定站点时一次只问一个。",
};

export const en: SettingsGithubMirrorsText = {
  title: "GitHub acceleration",
  enabledLabel: "Enable GitHub acceleration",
  enabledDescription: "Accelerate GitHub downloads through available mirrors, moving on to other mirrors and direct access when one is silent or fails",
  disabledDescription: "Mirror acceleration is off; connecting directly to GitHub only",
  strategyLabel: "Selection mode",
  modeAuto: "Auto fastest",
  modeFixed: "Fixed mirror",
  modeAutoHint: "Sort mirrors automatically by the latest speed test; uses the built-in order before testing",
  modeFixedHint: "Try the chosen site first and fall back sequentially to the rest if it fails",
  fixedSiteLabel: "Preferred site",
  fixedSiteDescription: "Tried first; falls back automatically when unavailable",
  fixedSiteAriaLabel: "Choose preferred GitHub acceleration site",
  sitesLabel: "Sites and fallback order",
  sitesSummary: (okCount, total) => `Speed test: ${okCount} of ${total} sites work`,
  sitesHintIdle: "Click Test speed to measure latency concurrently and rank sites automatically",
  sitesHintProbed: (okCount, total) => `Latest test: ${okCount}/${total} reachable; downloads follow the order below`,
  sitesHintFixed: (site) => `Using ${site} first, falling back in the order below`,
  directName: "GitHub direct",
  primaryBadge: "Primary",
  probe: "Test speed",
  probing: "Testing…",
  untested: "Not tested",
  latencyMs: (ms) => `${ms} ms`,
  timeout: "Timed out",
  httpError: (status) => `HTTP ${status}`,
  unreachable: "Unreachable",
  footnote: "Shared by app updates, the plugin market and voice/OCR models. Signature and SHA-256 checks always apply. With Auto fastest, when a source stays silent for 2 seconds the next one is asked too, up to 3 at once, and a large file comes from one source at a time, moving on if it turns slow. With a fixed mirror, sources are asked one at a time.",
};
