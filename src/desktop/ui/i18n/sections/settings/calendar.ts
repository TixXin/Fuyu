type Service = "feishu" | "dingtalk" | "wecom" | "icloud" | "google" | "outlook" | "microsoft" | "other";
type CountdownScope = "all" | "meetingsOnly";
type CountdownFormat = "titleMinutes" | "timeTitle" | "compact";
type CalendarHoldMinutes = 0 | 5 | 15 | -1;
type CalendarBannerMinutes = 0 | 1 | 3 | 5;
type WeekStartsOn = "auto" | "monday" | "sunday";
type HolidayRegionId = "cn" | "hk" | "tw" | "mo" | "us" | "gb" | "jp" | "kr" | "sg" | "ca" | "au" | "de" | "fr";

export type SettingsCalendarText = {
  island: string;
  remind: string;
  remindHint: string;
  remindOption: (minutes: number) => string;
  countdownScope: string;
  countdownScopeHint: string;
  countdownScopes: Record<CountdownScope, string>;
  countdownFormat: string;
  countdownFormatHint: string;
  countdownFormatNames: Record<CountdownFormat, string>;
  countdownFormatHints: Record<CountdownFormat, string>;
  demoLabel: string;
  demoTitle: string;
  demoCaption: (time: string, title: string, minutes: number) => string;
  demoCaptionOff: string;
  demoCaptionBanner: (detail: string) => string;
  demoBanner: string;
  demoBannerOff: string;
  showTitle: string;
  showTitleHint: string;
  holdMinutes: string;
  holdMinutesHint: string;
  holdOption: (minutes: CalendarHoldMinutes) => string;
  alertsGroup: string;
  bannerEnabled: string;
  bannerEnabledHint: string;
  bannerMinutes: string;
  bannerOption: (minutes: CalendarBannerMinutes) => string;
  holidayEveReminder: string;
  holidayEveReminderHint: string;
  pauseMediaOnJoin: string;
  pauseMediaOnJoinHint: string;
  customDomain: string;
  customDomainHint: string;
  customDomainPlaceholder: string;
  customDomainInvalid: string;
  panelGroup: string;
  filterGroup: string;
  agendaRange: string;
  agendaRangeHint: string;
  rangeTwoDays: string;
  rangeSevenDays: string;
  rangeWeek: string;
  hideDeclined: string;
  hideDeclinedHint: string;
  ignoreFreeInCountdown: string;
  ignoreFreeInCountdownHint: string;
  mergeDuplicateEvents: string;
  mergeDuplicateEventsHint: string;
  foldAllDay: string;
  foldAllDayHint: string;
  showWeekNumbers: string;
  showWeekNumbersHint: string;
  showInternationalFestivals: string;
  showInternationalFestivalsHint: string;
  weekStartsOn: string;
  weekStartsOnOptions: Record<WeekStartsOn, string>;
  includeTimedTodos: string;
  includeTimedTodosHint: string;
  sources: string;
  refreshNow: string;
  refreshing: string;
  refreshed: string;
  autoSync: (minutes: number) => string;
  syncedAt: (time: string) => string;
  syncFailed: (error: string, lastOk: string | null) => string;
  syncing: string;
  notSynced: string;
  sourcesFailed: string;
  noSources: string;
  icsFrom: (host: string) => string;
  remove: (name: string) => string;
  sourceShow: (name: string) => string;
  sourceHidden: string;
  subCalendarsCount: (count: number) => string;
  subCalendarsHiddenCount: (count: number, hidden: number) => string;
  subCalendarShow: (name: string) => string;
  subCalendarColor: (name: string) => string;
  subCalendarCountdownOn: string;
  subCalendarCountdownOff: string;
  subCalendarCountdownToggle: (name: string) => string;
  addHolidays: string;
  holidaysName: string;
  holidayRegionsRow: string;
  holidayRegionsHint: string;
  holidayNetworkHint: string;
  subscribeRegion: string;
  regionSubscribed: string;
  holidayRegionName: (region: string) => string;
  holidayRegions: Record<HolidayRegionId, string>;
  add: string;
  addOpen: string;
  cancelAdd: string;
  service: string;
  services: Record<Service, string>;
  steps: Record<Service, string[]>;
  name: string;
  server: string;
  username: string;
  password: string;
  link: string;
  addressOrLink: string;
  addressOrLinkPlaceholder: string;
  addButton: string;
  adding: string;
  graphSignIn: string;
  graphSigningIn: string;
  graphCancel: string;
  graphUnavailable: string;
  graphReauth: string;
};

export const zhCN: SettingsCalendarText = {
  island: "岛上倒计时",
  remind: "会前倒计时",
  remindHint: "会议开始前这么久，收起的岛显示会前倒计时，有会议链接时旁边带「加入」按钮。",
  remindOption: (minutes) => (minutes === 0 ? "不显示" : `${minutes} 分钟`),
  countdownScope: "倒计时范围",
  countdownScopeHint: "只在关注视频会议时，可以把没有会议链接的普通日程排除在收起的岛倒计时外。",
  countdownScopes: { all: "全部非全天日程", meetingsOnly: "仅含视频会议链接" },
  countdownFormat: "倒计时写法",
  countdownFormatHint: "选择收起的岛上怎么写会议的开始时间、标题和剩余分钟数。",
  countdownFormatNames: { titleMinutes: "标题和倒计时", timeTitle: "时间和标题", compact: "紧凑" },
  countdownFormatHints: {
    titleMinutes: "写会议标题和「10 分钟后」。",
    timeTitle: "先写开始时间，再写标题和剩余分钟，例如「14:00 周会 · 10m」。",
    compact: "只有图标和剩余分钟，最省地方。",
  },
  demoLabel: "会议提醒演示",
  demoTitle: "产品周会",
  demoCaption: (time, title, minutes) => `示例：${time} 的「${title}」，还有 ${minutes} 分钟。有会议链接时旁边带「加入」。`,
  demoCaptionOff: "会前倒计时关着，收起的岛不显示会议。在下面「岛上倒计时」里打开。",
  demoCaptionBanner: (detail) => `强提醒：${detail}弹一次横幅，有会议链接时带「立即加入」。`,
  demoBanner: "演示强提醒",
  demoBannerOff: "会前强提醒关着，打开后才会弹横幅。",
  showTitle: "显示会议标题",
  showTitleHint: "关掉后收起的岛与横幅提醒只写「会议」，共享屏幕时不会露出会议内容。",
  holdMinutes: "开始后保留时长",
  holdMinutesHint: "会议开始后收起的岛继续保留的时长；选直至会议结束时会动态显示剩余分钟数。",
  holdOption: (minutes) => {
    if (minutes === 0) return "开始即隐藏";
    if (minutes === -1) return "直至会议结束（显示剩余分钟）";
    return `开始后 ${minutes} 分钟`;
  },
  alertsGroup: "会前强提醒",
  bannerEnabled: "开会前弹出横幅",
  bannerEnabledHint: "按右边的提前量，临近开会时在岛上弹出一次提醒横幅，有会议链接时附带「立即加入」按钮。",
  bannerMinutes: "强提醒提前量",
  bannerOption: (minutes) => (minutes === 0 ? "准点" : `会前 ${minutes} 分钟`),
  holidayEveReminder: "调休和放假前一晚提醒",
  holidayEveReminderHint: "订阅了中国节假日时，前一天 20:00 后在岛上提醒一次：明天调休要上班，或者明天起放假。",
  pauseMediaOnJoin: "点击加入会议时自动暂停媒体",
  pauseMediaOnJoinHint: "点「加入」打开会议链接前，若当前正在播放音乐或视频则自动暂停。",
  customDomain: "自定义视频会议域名",
  customDomainHint: "填写企业私有视频会议域名后，日程地点里的 https://<域名>/… 链接也会识别为会议链接。",
  customDomainPlaceholder: "vc.corp.example.com",
  customDomainInvalid: "请输入有效的域名（如 vc.corp.example.com）",
  panelGroup: "日历面板",
  filterGroup: "哪些日程不算",
  agendaRange: "默认日程视图",
  agendaRangeHint: "打开日历页时默认展示的议程跨度，面板右上角也可以随时切换。",
  rangeTwoDays: "近两日",
  rangeSevenDays: "未来 7 天",
  rangeWeek: "周视图",
  hideDeclined: "隐藏已拒绝的日程",
  hideDeclinedHint: "不显示你已在日历邀请中选择「拒绝」的会议。",
  ignoreFreeInCountdown: "空闲日程不参与倒计时",
  ignoreFreeInCountdownHint: "标为「空闲 / 透明」的提醒日程仍显示在面板里，但不触发收起的岛倒计时和强提醒。",
  mergeDuplicateEvents: "合并多来源重复日程",
  mergeDuplicateEventsHint: "不同日历里标题、起止时间、是否全天相同的日程（两边都有地点时地点也相同）合并为一条，标出来自哪些日历，会前提醒只出一次。",
  foldAllDay: "在列表中折叠全天日程",
  foldAllDayHint: "同一天有多条全天日程时默认折叠其余项，点击可展开。",
  showWeekNumbers: "月历显示周数",
  showWeekNumbersHint: "在月历每行左侧显示 ISO 周数。",
  showInternationalFestivals: "显示国际节日",
  showInternationalFestivalsHint: "在月历与当日信息中标注常见国际节日与世界纪念日（如万圣节、感恩节、复活节、世界地球日等），优先级低于中国传统节日与节气。",
  weekStartsOn: "每周起始日",
  weekStartsOnOptions: { auto: "默认", monday: "周一", sunday: "周日" },
  includeTimedTodos: "以时间开头的待办并入日程",
  includeTimedTodosHint: "今天未完成的待办若以时间开头（如「15:00 周会」「9:30-10:00 站会」），自动排入日程并参与会前倒计时。",
  sources: "已添加的日历",
  refreshNow: "立即刷新",
  refreshing: "刷新中…",
  refreshed: "已刷新",
  autoSync: (minutes) => `后台每 ${minutes} 分钟自动同步一次；打开日历页或点「立即刷新」时马上同步。`,
  syncedAt: (time) => `上次同步 ${time}`,
  syncFailed: (error, lastOk) => (lastOk ? `同步失败：${error}（上次成功 ${lastOk}）` : `同步失败：${error}`),
  syncing: "正在同步…",
  notSynced: "还没同步",
  sourcesFailed: "读不出已添加的日历",
  noSources: "还没有日历。飞书、钉钉、Outlook、Google 都能加；只想看节假日，订阅一下就行，不用账号。",
  icsFrom: (host) => `订阅 · ${host}`,
  remove: (name) => `删除日历「${name}」`,
  sourceShow: (name) => `切换显示日历「${name}」`,
  sourceHidden: "已隐藏",
  subCalendarsCount: (count) => `${count} 个子日历`,
  subCalendarsHiddenCount: (count, hidden) => `${count} 个子日历 · 已隐藏 ${hidden}`,
  subCalendarShow: (name) => `切换显示子日历「${name}」`,
  subCalendarColor: (name) => `切换子日历「${name}」的颜色`,
  subCalendarCountdownOn: "参与倒计时",
  subCalendarCountdownOff: "仅面板显示",
  subCalendarCountdownToggle: (name) => `切换子日历「${name}」是否参与会前倒计时`,
  addHolidays: "订阅中国节假日",
  holidaysName: "中国节假日",
  holidayRegionsRow: "国家/地区节假日订阅",
  holidayRegionsHint: "按需订阅各国家/地区官方 iCloud 公共假期日历，可同时订阅多个地区，无需账号。",
  holidayNetworkHint: "节假日订阅网络异常时会自动退避重试，不再在收起岛提示；开启代理时已尝试直连兜底，可稍后点「重试」。",
  subscribeRegion: "订阅",
  regionSubscribed: "已订阅",
  holidayRegionName: (region) => `${region}节假日`,
  holidayRegions: {
    cn: "中国大陆",
    hk: "中国香港",
    tw: "中国台湾",
    mo: "中国澳门",
    us: "美国",
    gb: "英国",
    jp: "日本",
    kr: "韩国",
    sg: "新加坡",
    ca: "加拿大",
    au: "澳大利亚",
    de: "德国",
    fr: "法国",
  },
  add: "添加日历",
  addOpen: "添加",
  cancelAdd: "取消",
  service: "哪家的日历",
  services: { feishu: "飞书", dingtalk: "钉钉", wecom: "企业微信", icloud: "iCloud", google: "Google 日历", outlook: "Outlook（订阅链接）", microsoft: "Outlook / Microsoft 365（登录）", other: "其他" },
  steps: {
    feishu: ["打开飞书电脑版 → 日历 → 右上角设置。", "找到「CalDAV 同步」，点生成账号和密码。", "把账号和密码复制到下面。"],
    dingtalk: ["打开钉钉（6.0.8 或更新）→ 日历 → 设置。", "打开「CalDAV 同步」，会显示账号和密码。", "把账号和密码复制到下面。"],
    wecom: ["打开企业微信电脑版 → 日程 → 设置。", "选「同步至其他日历」→ CalDAV，会显示服务器、账号和密码。", "把三项复制到下面。"],
    icloud: ["在 account.apple.com 登录 → 登录与安全 → App 专用密码，新建一个。", "账号填 Apple ID 邮箱，密码填刚生成的 App 专用密码。"],
    google: ["在电脑浏览器打开 Google 日历 → 设置 → 左侧选要显示的日历。", "在「集成日历」里复制「iCal 格式的私密地址」，粘贴到下面。"],
    outlook: ["在 outlook.com 打开设置 → 日历 → 共享日历 → 发布日历。", "选日历和「可以查看所有详细信息」，发布后复制 ICS 链接，粘贴到下面。"],
    microsoft: ["点下面的登录按钮，会在浏览器里打开微软的登录页。", "登录并同意只读日历后回到浮屿，日历和子日历会自动读进来。"],
    other: ["粘贴日历服务器地址（CalDAV）或 .ics 订阅链接。", "是服务器地址时，再填账号和密码。"],
  },
  name: "名称（可不填）",
  server: "服务器地址",
  username: "账号",
  password: "密码",
  link: "订阅链接",
  addressOrLink: "地址或链接",
  addressOrLinkPlaceholder: "https://… 或 webcal://…",
  addButton: "读取并添加",
  adding: "正在读取…",
  graphSignIn: "登录 Microsoft 账户",
  graphSigningIn: "等你在浏览器里完成登录…",
  graphCancel: "取消登录",
  graphUnavailable: "这个版本还没有开通 Microsoft 登录，可以先用「Outlook（订阅链接）」。",
  graphReauth: "重新登录",
};

export const en: SettingsCalendarText = {
  island: "Collapsed countdown",
  remind: "Countdown before a meeting",
  remindHint: "This long before a meeting starts, the collapsed island counts down, with a Join button when it has a meeting link.",
  remindOption: (minutes) => (minutes === 0 ? "Off" : `${minutes} min`),
  countdownScope: "Countdown scope",
  countdownScopeHint: "Count down every timed event, or only events that include a video meeting link.",
  countdownScopes: { all: "All timed events", meetingsOnly: "Video meetings only" },
  countdownFormat: "Bar format",
  countdownFormatHint: "Choose how the start time, title and remaining minutes appear on the bar.",
  countdownFormatNames: { titleMinutes: "Title + countdown", timeTitle: "Time + title", compact: "Compact" },
  countdownFormatHints: {
    titleMinutes: "The meeting's title and \"in 10 min\".",
    timeTitle: "The start time first, then the title and minutes left, like \"14:00 Standup · 10m\".",
    compact: "Only an icon and the minutes left, the narrowest.",
  },
  demoLabel: "Meeting reminder demo",
  demoTitle: "Product sync",
  demoCaption: (time, title, minutes) => `Example: "${title}" at ${time}, ${minutes} min away. A Join button shows when it has a meeting link.`,
  demoCaptionOff: "The countdown is off, so the collapsed island shows no meetings. Turn it on under Collapsed countdown below.",
  demoCaptionBanner: (detail) => `Strong reminder: one banner (${detail}), with Join now when it has a meeting link.`,
  demoBanner: "Show the banner",
  demoBannerOff: "The strong reminder is off; turn it on to get the banner.",
  showTitle: "Show the meeting's title",
  showTitleHint: "Off shows only \"Meeting\" on the bar and banner, so a shared screen does not reveal what the meeting is about.",
  holdMinutes: "Keep after start",
  holdMinutesHint: "How long the countdown stays once the meeting starts, or keep until the meeting ends.",
  holdOption: (minutes) => {
    if (minutes === 0) return "Hide at start";
    if (minutes === -1) return "Until meeting ends (time left)";
    return `${minutes} min after start`;
  },
  alertsGroup: "Strong reminder",
  bannerEnabled: "Pop up an island reminder banner",
  bannerEnabledHint: "Show a one-time banner on the island at the lead time on the right, with a Join now button when a link is available.",
  bannerMinutes: "Banner lead time",
  bannerOption: (minutes) => (minutes === 0 ? "At start" : `${minutes} min before`),
  holidayEveReminder: "Remind the evening before make-up workdays and days off",
  holidayEveReminderHint: "With China's holidays subscribed, the island reminds you once after 20:00 the day before a make-up workday or the first day off.",
  pauseMediaOnJoin: "Pause media when joining",
  pauseMediaOnJoinHint: "Pause active music or video playback automatically right before opening a meeting link.",
  customDomain: "Custom meeting domain",
  customDomainHint: "Recognize https://<domain>/… links in event locations for self-hosted video conferencing.",
  customDomainPlaceholder: "vc.corp.example.com",
  customDomainInvalid: "Enter a valid domain such as vc.corp.example.com",
  panelGroup: "Calendar panel",
  filterGroup: "Events to leave out",
  agendaRange: "Default agenda view",
  agendaRangeHint: "How many days open by default in the calendar panel; also switchable in the panel header.",
  rangeTwoDays: "2 days",
  rangeSevenDays: "7 days",
  rangeWeek: "Week view",
  hideDeclined: "Hide declined events",
  hideDeclinedHint: "Hide invitations you have declined.",
  ignoreFreeInCountdown: "Skip free events in countdown",
  ignoreFreeInCountdownHint: "Keep free / transparent events in the list without triggering countdowns or banners.",
  mergeDuplicateEvents: "Merge duplicate events",
  mergeDuplicateEventsHint: "Combine events from multiple calendars with the same title, start/end time, and all-day status (unless both list different locations) into one, showing all sources and reminding once.",
  foldAllDay: "Fold extra all-day events",
  foldAllDayHint: "Collapse additional all-day events when a day has more than one.",
  showWeekNumbers: "Show week numbers",
  showWeekNumbersHint: "Show ISO week numbers alongside the monthly grid.",
  showInternationalFestivals: "Show international festivals",
  showInternationalFestivalsHint: "Show well-known international holidays and observances (Halloween, Thanksgiving, Easter, Earth Day, etc.) on the month grid and day header.",
  weekStartsOn: "Week starts on",
  weekStartsOnOptions: { auto: "Auto", monday: "Mon", sunday: "Sun" },
  includeTimedTodos: "Include timed todos in schedule",
  includeTimedTodosHint: "Treat incomplete todos starting with a time (\"15:00 Weekly sync\", \"9:30-10:00 Standup\") as today's events.",
  sources: "Your calendars",
  refreshNow: "Refresh now",
  refreshing: "Refreshing…",
  refreshed: "Refreshed",
  autoSync: (minutes) => `Synced in the background every ${minutes} minutes, and right away when you open the calendar page or click Refresh now.`,
  syncedAt: (time) => `Last synced ${time}`,
  syncFailed: (error, lastOk) => (lastOk ? `Sync failed: ${error} (last synced ${lastOk})` : `Sync failed: ${error}`),
  syncing: "Syncing…",
  notSynced: "Not synced yet",
  sourcesFailed: "Could not read your calendars",
  noSources: "No calendar yet. Add Outlook, Google, iCloud and others, or subscribe to public holidays without an account.",
  icsFrom: (host) => `Subscription · ${host}`,
  remove: (name) => `Delete the calendar "${name}"`,
  sourceShow: (name) => `Toggle visibility of "${name}"`,
  sourceHidden: "Hidden",
  subCalendarsCount: (count) => `${count} sub-calendars`,
  subCalendarsHiddenCount: (count, hidden) => `${count} sub-calendars · ${hidden} hidden`,
  subCalendarShow: (name) => `Toggle visibility of "${name}"`,
  subCalendarColor: (name) => `Cycle color of "${name}"`,
  subCalendarCountdownOn: "In countdown",
  subCalendarCountdownOff: "Panel only",
  subCalendarCountdownToggle: (name) => `Toggle countdown participation for "${name}"`,
  addHolidays: "Subscribe to China's holidays",
  holidaysName: "China holidays",
  holidayRegionsRow: "Regional public holidays",
  holidayRegionsHint: "Subscribe to official iCloud public holiday calendars by country or region; multiple regions can be active together without an account.",
  holidayNetworkHint: "Public holiday feeds back off automatically and stay off the collapsed bar. Direct fallback was tried when a proxy is active; click Retry later.",
  subscribeRegion: "Subscribe",
  regionSubscribed: "Subscribed",
  holidayRegionName: (region) => `${region} holidays`,
  holidayRegions: {
    cn: "China mainland",
    hk: "Hong Kong",
    tw: "Taiwan",
    mo: "Macao",
    us: "United States",
    gb: "United Kingdom",
    jp: "Japan",
    kr: "South Korea",
    sg: "Singapore",
    ca: "Canada",
    au: "Australia",
    de: "Germany",
    fr: "France",
  },
  add: "Add a calendar",
  addOpen: "Add",
  cancelAdd: "Cancel",
  service: "Service",
  services: { feishu: "Feishu / Lark", dingtalk: "DingTalk", wecom: "WeCom", icloud: "iCloud", google: "Google Calendar", outlook: "Outlook (subscription link)", microsoft: "Outlook / Microsoft 365 (sign in)", other: "Other" },
  steps: {
    feishu: ["Open Feishu on your computer → Calendar → Settings at the top right.", "Find \"CalDAV sync\" and generate an account and password.", "Copy them below."],
    dingtalk: ["Open DingTalk (6.0.8 or later) → Calendar → Settings.", "Turn on \"CalDAV sync\"; it shows an account and password.", "Copy them below."],
    wecom: ["Open WeCom on your computer → Schedule → Settings.", "Choose \"Sync to other calendars\" → CalDAV; it shows a server, account and password.", "Copy all three below."],
    icloud: ["At account.apple.com → Sign-In and Security → App-Specific Passwords, create one.", "The account is your Apple ID email; the password is the app-specific one."],
    google: ["Open Google Calendar in a browser → Settings → pick the calendar on the left.", "Under \"Integrate calendar\", copy \"Secret address in iCal format\" and paste it below."],
    outlook: ["At outlook.com open Settings → Calendar → Shared calendars → Publish a calendar.", "Pick the calendar and \"Can view all details\", publish, then copy the ICS link below."],
    microsoft: ["Press the sign-in button below; Microsoft's sign-in page opens in your browser.", "Sign in and allow read-only calendar access, then come back; your calendars are read in automatically."],
    other: ["Paste a calendar server address (CalDAV) or an .ics subscription link.", "For a server, also fill in the account and password."],
  },
  name: "Name (optional)",
  server: "Server",
  username: "Account",
  password: "Password",
  link: "Subscription link",
  addressOrLink: "Address or link",
  addressOrLinkPlaceholder: "https://… or webcal://…",
  addButton: "Read and add",
  adding: "Reading…",
  graphSignIn: "Sign in with Microsoft",
  graphSigningIn: "Waiting for you to finish in the browser…",
  graphCancel: "Cancel sign-in",
  graphUnavailable: "Signing in with Microsoft is not set up in this build yet; use \"Outlook (subscription link)\" for now.",
  graphReauth: "Sign in again",
};
