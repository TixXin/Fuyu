export type SettingsMessageSourcesText = {
  noticeTitle: string;
  noticeLabel: string;
  noticeLine: string;
  noticeBanner: string;
  noticePanel: string;
  noticeHint: string;
  noticeLineHint: string;
  noticeBannerHint: string;
  noticePanelHint: string;
  sourcesOn: (count: number) => string;
  mailCount: (count: number) => string;
  barContent: string;
  barContentHint: string;
  barContentHintMac: string;
  barContentOptions: Record<"auto" | "full" | "icon", string>;
  panelSeconds: string;
  panelSecondsValue: (seconds: number) => string;
  otpCopyLabel: string;
  otpCopyDescription: string;
  mainTitle: string;
  mainHint: string;
  mainHintMac: string;
  summaryHint: string;
  summaryHintMac: string;
  allReceiving: string;
  connecting: (count: number) => string;
  needsAttention: (count: number) => string;
  capability: { full: string; mentions: string; remind: string; count: string; mail: string };
  waitingForAccessMac: string;
  accessTitleMac: string;
  accessBodyMac: string;
  accessActionMac: string;
  moreApps: (count: number) => string;
  fewerApps: (count: number) => string;
  mailNeedsCode: (total: number, stale: number) => string;
  mailEmptyHint: string;
  afterTitle: string;
  autoClearLabel: string;
  autoClearDescription: string;
  autoClearDescriptionMac: string;
  stage: {
    label: string;
    sampleLabel: string;
    sampleQQ: string;
    sampleWeChat: string;
    sampleMail: string;
    replay: string;
    tryOnIsland: string;
    trySent: string;
    captionLine: string;
    captionBanner: string;
    captionPanel: (seconds: number) => string;
    panelTitle: (count: number) => string;
    now: string;
    minuteAgo: string;
    friend: string;
    friendBody: string;
    wechatFriend: string;
    wechatBody: string;
    newMessage: string;
    newReminder: string;
    mailSender: string;
    mailBody: (code: string) => string;
  };
  imOthersTitle: string;
  installedBadge: string;
  imOthersHint: string;
  imOthersHintMac: string;
  imContentHint: Record<"telegram" | "discord" | "whatsapp" | "tim" | "feishu" | "dingtalk" | "wecom" | "line", string>;
};

export const zhCN: SettingsMessageSourcesText = {
  noticeTitle: "新消息提示",
  noticeLabel: "提示方式",
  noticeLine: "一行预览",
  noticeBanner: "横幅",
  noticePanel: "展开面板",
  noticeHint: "横幅在收起的岛下方弹出一张卡片，写发送人、摘要和时间，几秒后收回，鼠标停在上面时不收，点它打开对应的程序；微信读不到内容，卡片只写「有新提醒」。展开面板让岛自己展开到消息页，只列这次到达的消息（含微信），到时间自己收起，在面板里点过就不再自动收起。",
  noticeLineHint: "收起的岛上滚过一行",
  noticeBannerHint: "岛下方弹出一张卡片",
  noticePanelHint: "岛自己展开到消息页",
  sourcesOn: (count) => (count === 0 ? "还没有开启的来源" : `已开 ${count} 个来源`),
  mailCount: (count) => (count === 0 ? "还没有添加邮箱" : `${count} 个邮箱`),
  barContent: "收起时新消息显示",
  barContentHint: "自动：岛在任务栏上时只显示图标，在别处显示图标和内容。只显示图标时，几个来源的图标并排，点它打开最新的那条；系统和插件的提示照常显示文字。",
  barContentHintMac: "只显示图标时，几个来源的图标并排，点它打开最新的那条；系统和插件的提示照常显示文字。",
  barContentOptions: { auto: "自动", full: "图标和内容", icon: "只显示图标" },
  panelSeconds: "面板停留时间",
  panelSecondsValue: (seconds) => `${seconds} 秒`,
  otpCopyLabel: "识别通知中的验证码",
  otpCopyDescription: "新邮件或通知含有验证码时，在横幅、弹出面板和阅读页显示一键复制按钮",
  mainTitle: "常用",
  mainHint: "QQ 读的是 Windows 通知，需要 QQ 已登录并开启系统通知。微信监听任务栏的闪烁提醒，需要微信保持登录；不打开「显示联系人和消息摘要」时，只知道有新提醒，不知道是谁、说了什么。",
  mainHintMac: "QQ 和微信看的是程序坞图标上的未读数，数字变多时提醒。需要它们开着，并在「系统设置 → 隐私与安全性 → 辅助功能」里允许浮屿。",
  summaryHint: "聊天软件读的是系统通知和任务栏闪烁，消息只留在这次运行的内存里。",
  summaryHintMac: "Mac 上看的是程序坞图标的未读数，所以聊天软件读不到是谁、说了什么；邮箱不受影响。",
  allReceiving: "都在正常接收",
  connecting: (count) => `${count} 个连接中`,
  needsAttention: (count) => `${count} 个要处理`,
  capability: {
    full: "能看到发送人和内容",
    mentions: "群里 @ 你的消息能看到内容",
    remind: "只提示有新消息",
    count: "只知道未读数变多了",
    mail: "发件人和主题，正文在岛上读",
  },
  waitingForAccessMac: "等辅助功能权限",
  accessTitleMac: "还没有辅助功能权限",
  accessBodyMac: "聊天软件的未读数读不到。在「系统设置 → 隐私与安全性 → 辅助功能」里允许浮屿，开一次所有聊天软件都能用。",
  accessActionMac: "打开系统设置",
  moreApps: (count) => `还有 ${count} 款没检测到安装`,
  fewerApps: (count) => `收起没检测到的 ${count} 款`,
  mailNeedsCode: (total, stale) => `${total} 个邮箱，${stale} 个要重新授权`,
  mailEmptyHint: "用授权码登录，只同步邮件头，正文点开才读",
  afterTitle: "消息到了之后",
  autoClearLabel: "看过后从岛上去掉",
  autoClearDescription: "切到那个软件、或在岛上点开它之后，去掉在那之前到的消息；之后到的留着",
  autoClearDescriptionMac: "切到那个软件、程序坞上的未读角标消失、或在岛上点开它之后，去掉在那之前到的消息；之后到的留着",
  stage: {
    label: "提示方式演示",
    sampleLabel: "示例",
    sampleQQ: "QQ 消息",
    sampleWeChat: "微信提醒",
    sampleMail: "带验证码的邮件",
    replay: "再演示一次",
    tryOnIsland: "在真岛上试一下",
    trySent: "已发到岛上",
    captionLine: "收起的岛上滚过一行，几秒后恢复",
    captionBanner: "岛下方弹出一张卡片，几秒后收回；鼠标停在上面不收",
    captionPanel: (seconds) => `岛自己展开，只列这次到的消息，${seconds} 秒后收起`,
    panelTitle: (count) => `新消息 · ${count}`,
    now: "刚刚",
    minuteAgo: "1 分钟前",
    friend: "饭搭子",
    friendBody: "奶茶到了，下楼拿",
    wechatFriend: "老己",
    wechatBody: "周报写完了吗",
    newMessage: "有新消息",
    newReminder: "有新提醒",
    mailSender: "账号服务",
    mailBody: (code) => `验证码 ${code}，10 分钟内有效`,
  },
  imOthersTitle: "更多聊天软件",
  installedBadge: "已安装",
  imOthersHint: "读取系统通知中的发送人和摘要，客户端未发系统通知但闪烁任务栏时兜底显示「有新提醒」，只保留在本次运行的内存中。",
  imOthersHintMac: "看程序坞图标上的未读数，数字变多时提醒；需要对应应用开着，并在「系统设置 → 隐私与安全性 → 辅助功能」里允许浮屿。",
  imContentHint: {
    telegram: "Telegram 默认用自己的弹窗，浮屿只看得到任务栏闪烁，所以只提示「有新提醒」。在 Telegram「Settings → Notifications and Sounds」里打开「Use Windows notifications」，就能显示发送人和内容。",
    discord: "Discord 发 Windows 系统通知，浮屿从通知里读发送人和内容。看不到时，在 Windows「设置 → 系统 → 通知」里允许 Discord，并在 Discord「用户设置 → 通知」里打开桌面通知。",
    whatsapp: "WhatsApp 发 Windows 系统通知，浮屿从通知里读发送人和内容。看不到内容时，在 WhatsApp「设置 → 通知」里打开「显示预览」，并在 Windows「设置 → 系统 → 通知」里允许 WhatsApp。",
    tim: "TIM 只用自己的弹窗，不发 Windows 系统通知，浮屿只看得到任务栏闪烁，所以只提示「有新提醒」，TIM 里也没有能改的设置。",
    feishu: "飞书发 Windows 系统通知，浮屿从通知里读发送人和内容。只提示「有新提醒」时，在 Windows「设置 → 系统 → 通知」里允许飞书，并在飞书「设置 → 通知」里打开横幅通知和消息内容。",
    dingtalk: "钉钉只给群里 @ 你的消息发 Windows 系统通知，这类消息能看到发送人和内容；其他消息钉钉用自己的弹窗，浮屿只看得到任务栏闪烁，只提示「有新提醒」。",
    wecom: "企业微信只用自己的弹窗，不发 Windows 系统通知，浮屿只看得到任务栏闪烁，所以只提示「有新提醒」。企业微信里的「通知显示消息详情」只管它自己的弹窗，浮屿读不到；微信那种读界面的办法对企业微信用不上。",
    line: "LINE 默认用自己的弹窗，浮屿只看得到任务栏闪烁，所以只提示「有新提醒」。在 LINE「设置 → 提醒」里把提醒方式切到 Windows 通知并打开显示消息内容，同时在 Windows「设置 → 系统 → 通知」里允许 LINE，就能显示发送人和内容。",
  },
};

export const en: SettingsMessageSourcesText = {
  noticeTitle: "New messages",
  noticeLabel: "Show as",
  noticeLine: "One line",
  noticeBanner: "Banner",
  noticePanel: "Open panel",
  noticeHint: "A banner drops a card below the collapsed island with the sender, a summary and the time, and slides back after a few seconds unless the pointer rests on it; clicking it opens the app. WeChat gives no message text, so its card only says there is a new reminder. Open panel opens the island on the Messages page with just the new messages (WeChat included) and closes it again in time, unless you click inside.",
  noticeLineHint: "One line scrolls across the collapsed island",
  noticeBannerHint: "A card drops below the island",
  noticePanelHint: "The island opens on Messages by itself",
  sourcesOn: (count) => (count === 0 ? "No sources on yet" : count === 1 ? "1 source on" : `${count} sources on`),
  mailCount: (count) => (count === 0 ? "No mailboxes yet" : count === 1 ? "1 mailbox" : `${count} mailboxes`),
  barContent: "While collapsed, show",
  barContentHint: "Automatic: just the icon while the island is on the taskbar, icon and text elsewhere. With icons only, several apps sit side by side and a click opens the latest message; system and plugin notices keep their text.",
  barContentHintMac: "With icons only, several apps sit side by side and a click opens the latest message; system and plugin notices keep their text.",
  barContentOptions: { auto: "Automatic", full: "Icon and text", icon: "Icon only" },
  panelSeconds: "Panel stays for",
  panelSecondsValue: (seconds) => `${seconds} s`,
  otpCopyLabel: "Detect verification codes",
  otpCopyDescription: "Show a one-click copy button on banners, arrival cards and the mail reader when a verification code is found",
  mainTitle: "Everyday",
  mainHint: "QQ is read from Windows notifications, so it must be signed in with system notifications on. WeChat is watched for taskbar flashes and must stay signed in; unless \"Show the contact and message\" is on, it only knows that something came, not who or what.",
  mainHintMac: "QQ and WeChat are watched through the unread count on their Dock icons. They must be running, and Fuyu allowed under System Settings > Privacy & Security > Accessibility.",
  summaryHint: "Chat apps are read from system notifications and taskbar flashes; messages stay in memory for this run only.",
  summaryHintMac: "On a Mac the unread count on each Dock icon is watched, so chat apps cannot tell who wrote or what; mail is not affected.",
  allReceiving: "All receiving",
  connecting: (count) => `${count} connecting`,
  needsAttention: (count) => `${count} to fix`,
  capability: {
    full: "Shows the sender and message",
    mentions: "Shows the message when you're @-mentioned in a group",
    remind: "Only says something new came",
    count: "Only knows the unread count went up",
    mail: "Sender and subject; read the body on the island",
  },
  waitingForAccessMac: "Waiting for Accessibility access",
  accessTitleMac: "Accessibility access is missing",
  accessBodyMac: "Unread counts of chat apps cannot be read. Allow Fuyu under System Settings > Privacy & Security > Accessibility; once covers every chat app.",
  accessActionMac: "Open System Settings",
  moreApps: (count) => `${count} more not found on this computer`,
  fewerApps: (count) => `Hide the ${count} not found`,
  mailNeedsCode: (total, stale) => `${total === 1 ? "1 mailbox" : `${total} mailboxes`}, ${stale} to re-authorize`,
  mailEmptyHint: "Signs in with an authorization code; only headers sync, the body loads when you open a message",
  afterTitle: "After a message arrives",
  autoClearLabel: "Remove from the island once seen",
  autoClearDescription: "When that app comes to the front or you open it from the island, messages that arrived before then are removed; later ones stay",
  autoClearDescriptionMac: "When that app comes to the front, its Dock badge clears or you open it from the island, messages that arrived before then are removed; later ones stay",
  stage: {
    label: "Notice style demo",
    sampleLabel: "Sample",
    sampleQQ: "QQ message",
    sampleWeChat: "WeChat reminder",
    sampleMail: "Mail with a code",
    replay: "Play again",
    tryOnIsland: "Try it on the island",
    trySent: "Sent to the island",
    captionLine: "One line scrolls across the collapsed island, then it goes back",
    captionBanner: "A card appears below the island and leaves after a few seconds, unless the pointer rests on it",
    captionPanel: (seconds) => `The island opens with just the new messages and closes after ${seconds} s`,
    panelTitle: (count) => `New · ${count}`,
    now: "now",
    minuteAgo: "1 min ago",
    friend: "Lunch buddy",
    friendBody: "Boba is here, come down",
    wechatFriend: "Sam",
    wechatBody: "Is the weekly report done?",
    newMessage: "New message",
    newReminder: "New reminder",
    mailSender: "Account service",
    mailBody: (code) => `Code ${code}, valid for 10 minutes`,
  },
  imOthersTitle: "More chat apps",
  installedBadge: "Installed",
  imOthersHint: "Reads the sender and preview from system notifications, falls back to a taskbar-flash reminder when an app uses its own popups, and keeps items in memory for this run only.",
  imOthersHintMac: "Watches the unread count on each app's Dock icon and tells you when it goes up; the app must be running and Fuyu allowed under System Settings > Privacy & Security > Accessibility.",
  imContentHint: {
    telegram: "Telegram uses its own popups by default, so Fuyu only sees the taskbar flash and shows 'New reminder'. Turn on Settings > Notifications and Sounds > Use Windows notifications in Telegram to show the sender and message.",
    discord: "Discord sends Windows notifications, and Fuyu reads the sender and message from them. If nothing shows, allow Discord under Windows Settings > System > Notifications and turn on desktop notifications in Discord's User Settings > Notifications.",
    whatsapp: "WhatsApp sends Windows notifications, and Fuyu reads the sender and message from them. If the message is missing, turn on Show previews under Settings > Notifications in WhatsApp and allow WhatsApp under Windows Settings > System > Notifications.",
    tim: "TIM only uses its own popups and sends no Windows notifications, so Fuyu only sees the taskbar flash and shows 'New reminder'; TIM has no setting that changes this.",
    feishu: "Feishu sends Windows notifications, and Fuyu reads the sender and message from them. If you only see 'New reminder', allow Feishu under Windows Settings > System > Notifications and turn on banners with message content under Settings > Notifications in Feishu.",
    dingtalk: "DingTalk sends Windows notifications only for group messages that @-mention you, which show the sender and message; for everything else it uses its own popups, so Fuyu only sees the taskbar flash and shows 'New reminder'.",
    wecom: "WeCom only uses its own popups and sends no Windows notifications, so Fuyu only sees the taskbar flash and shows 'New reminder'. WeCom's 'Show message details in notifications' only affects its own popups, which Fuyu cannot read; the way Fuyu reads WeChat does not work for WeCom.",
    line: "LINE uses its own popups by default, so Fuyu only sees the taskbar flash and shows 'New reminder'. Switch the notification style to Windows notifications and turn on showing message content under LINE Settings > Notifications, and allow LINE under Windows Settings > System > Notifications, to show the sender and message.",
  },
};
