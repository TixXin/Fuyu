import type { CategoryState, OptionalSyncGroup, SyncCategory, SyncPhase } from "../../features/sync/api";
import { en as encryptionEn, zhCN as encryptionZhCN, type SyncEncryptionText } from "./syncEncryption.ts";
import { en as lanEn, zhCN as lanZhCN, type SyncLanText } from "./syncLan.ts";

export type SyncText = {
  status: {
    groupTitle: string;
    syncNow: string;
    syncingAction: string;
    neverSynced: string;
    lastSynced: (time: string) => string;
    skippedFiles: (count: number) => string;
    devices: (count: number) => string;
    encrypted: string;
    notEncrypted: string;
    lanLink: string;
    manage: string;
    manageDone: string;
    phases: Record<SyncPhase, { headline: string; hint: string }>;
    webdavUnavailable: { headline: string; hint: string };
    webdavError: { headline: string; hint: string };
  };
  confirm: {
    title: string;
    manyDeletions: (category: string, removed: number, total: number) => string;
    remoteCleared: string;
    hint: string;
    approve: string;
    stopSync: string;
    encryptionRemovedTitle: string;
    encryptionRemoved: string;
    encryptionRemovedHint: string;
    encryptionRemovedApprove: string;
  };
  backend: {
    groupTitle: string;
    methodLabel: string;
    methods: {
      folder: string;
      webdav: string;
      lan: string;
    };
    folderTitle: string;
    folderUnset: string;
    folderPickerTitle: string;
    chooseFolder: string;
    changeFolder: string;
    revealFolder: string;
    stopSync: string;
    stopConfirm: string;
    stopCancel: string;
    webdav: {
      urlLabel: string;
      urlHint: string;
      httpWarning: string;
      urlPlaceholder: string;
      usernameLabel: string;
      usernamePlaceholder: string;
      passwordLabel: string;
      passwordHint: string;
      passwordSavedHint: string;
      passwordPlaceholder: string;
      passwordSavedPlaceholder: string;
      testAction: string;
      testingAction: string;
      testOk: string;
      saveAction: string;
      updateAction: string;
      forgetPassword: string;
      forgetConfirm: string;
      activeBadge: string;
    };
    lan: SyncLanText;
    hint: string;
    footnote: string;
  };
  encryption: SyncEncryptionText;
  guide: {
    groupTitle: string;
    methodTitle: string;
    methodHint: string;
    folderTitle: string;
    folderHint: string;
    webdavTitle: string;
    webdavHint: string;
    lanTitle: string;
    lanHint: string;
    encryptionTitle: string;
    encryptionHint: string;
    later: string;
  };
  categories: {
    groupTitle: string;
    footnote: string;
    states: Record<CategoryState, string>;
    items: Record<SyncCategory, { title: string; description: string; hint: string }>;
    needsEncryption: string;
  };
  optional: {
    groupTitle: string;
    footnote: string;
    summary: (on: number, total: number) => string;
    items: Record<OptionalSyncGroup, { title: string; description: string }>;
  };
  devices: {
    groupTitle: string;
    empty: string;
    emptyHint: string;
    thisDevice: string;
    stale: string;
    platforms: {
      windows: string;
      macos: string;
      linux: string;
    };
    meta: (platform: string, version: string, time: string) => string;
  };
  help: {
    groupTitle: string;
    footnote: string;
    items: {
      nutstoreWebdav: { title: string; description: string };
      nextcloudWebdav: { title: string; description: string };
      synologyWebdav: { title: string; description: string };
      cloudDrive: { title: string; description: string };
      nutstore: { title: string; description: string };
      syncthing: { title: string; description: string };
      nas: { title: string; description: string };
    };
  };
};

export const zhCN: SyncText = {
  status: {
    groupTitle: "同步状态",
    syncNow: "立即同步",
    syncingAction: "正在同步…",
    neverSynced: "还没有完成过同步",
    lastSynced: (time) => `上次同步：${time}`,
    skippedFiles: (count) => `跳过了 ${count} 个暂不可读的远端文件，将在下一轮重试`,
    devices: (count) => `${count} 台设备`,
    encrypted: "已加密",
    notEncrypted: "没加密",
    lanLink: "局域网直连，链路已加密",
    manage: "更换…",
    manageDone: "收起",
    phases: {
      off: {
        headline: "尚未开启跨设备同步",
        hint: "选择同步文件夹或配置 WebDAV 后，待办、短语、书签和通用设置会在多台电脑之间按条自动合并。",
      },
      idle: {
        headline: "同步已就绪",
        hint: "本机改动 5 秒后自动推送，每 5 分钟及打开本页时自动拉取合并。",
      },
      syncing: {
        headline: "正在合并多端数据…",
        hint: "正在读取各设备记录并按混合逻辑时钟逐条比对。",
      },
      folderMissing: {
        headline: "同步文件夹暂时不在",
        hint: "网盘尚未挂载或共享盘已断开，本轮已安全跳过，不会误删任何数据。",
      },
      needsConfirm: {
        headline: "检测到大量删除，已暂停等待确认",
        hint: "为防止误清空网盘目录波及本机数据，合并已在写入前刹停。",
      },
      newerVersion: {
        headline: "远端包含更高版本写入的数据",
        hint: "另一台电脑上的浮屿版本更新，请先升级本机应用后再继续同步该类别。",
      },
      locked: {
        headline: "远端已开启端到端加密，等待本机解锁",
        hint: "请在下方「端到端加密」中输入同步口令或恢复密钥，解锁后自动合并数据。",
      },
      error: {
        headline: "上一次同步未完成",
        hint: "请检查同步文件夹读写权限或网盘客户端状态后重试。",
      },
    },
    webdavUnavailable: {
      headline: "暂无法连接 WebDAV 服务器",
      hint: "网络已断开、请求触发限流退避或服务器繁忙，本轮已安全跳过，恢复后自动继续。",
    },
    webdavError: {
      headline: "上一次 WebDAV 同步未完成",
      hint: "请检查服务器地址、用户名与应用密码后重试。",
    },
  },
  confirm: {
    title: "需要确认删除操作",
    manyDeletions: (category, removed, total) => `远端合并将从「${category}」中删除 ${removed} / ${total} 条记录。`,
    remoteCleared: "远端同步目录中的设备数据已被清空或移走。",
    hint: "如果这是你在另一台电脑上主动清理的，点「确认继续」应用删除；如果是网盘还没同步完或选错了目录，请先更换目录或等网盘就绪后再试。",
    approve: "确认继续",
    stopSync: "停止同步",
    encryptionRemovedTitle: "加密信息对不上，已停下",
    encryptionRemoved: "这个同步位置加密过，或者那里有加密过的文件，但加密说明文件（meta.json）不在，或者写着没加密。为了不把内容不加密地传上去，同步先停下了；确认之前不会往那里写，也不会合并那里的内容。",
    encryptionRemovedHint: "如果刚连上，或者刚在另一台电脑上开启了端到端加密，可能是网盘还没下载完：先等它下完，之后会改成让你输入口令。也可能是你在另一台电脑上关掉了端到端加密，或者 meta.json 不见了，比如目录被清空或替换过。是你自己关的，点「继续不加密同步」：这台电脑的内容会不加密地写到那里，剩下的加密文件会跳过。不是的话点「停止同步」，检查目录里的文件和谁能改这个目录或账号；重新连接后会再问一次，选之前不会上传。要重新加密：目录是空的，就在「端到端加密」里开启；还留着加密过的文件，先找回 meta.json，或删掉 fuyu-sync 文件夹再开启。",
    encryptionRemovedApprove: "继续不加密同步",
  },
  backend: {
    groupTitle: "同步方式",
    methodLabel: "同步通道",
    methods: {
      folder: "同步文件夹",
      webdav: "WebDAV",
      lan: "局域网",
    },
    folderTitle: "同步文件夹",
    folderUnset: "未选择（首次使用请手动指定一个空目录或已有的 fuyu-sync 上级目录）",
    folderPickerTitle: "选择跨设备同步文件夹",
    chooseFolder: "选择文件夹…",
    changeFolder: "更换…",
    revealFolder: "在文件夹中显示",
    stopSync: "停止同步",
    stopConfirm: "确认停止",
    stopCancel: "取消",
    webdav: {
      urlLabel: "服务器目录地址",
      urlHint: "公网服务须用 https://（局域网 NAS 可用 http://），请指向已建好的子目录",
      httpWarning: "http:// 地址不加密传输：同一网络里的人能看到账号密码和没开端到端加密的同步内容。能用 https 就用 https。",
      urlPlaceholder: "https://dav.jianguoyun.com/dav/我的坚果云/",
      usernameLabel: "用户名 / 账号",
      usernamePlaceholder: "例如邮箱或 NAS 账号名",
      passwordLabel: "应用密码",
      passwordHint: "仅保存在本机系统钥匙串 / 凭据管理器中，不写入配置文件也不同步",
      passwordSavedHint: "已保存在本机系统钥匙串中；留空则沿用当前地址与账号的已存密码",
      passwordPlaceholder: "填写第三方应用密码",
      passwordSavedPlaceholder: "已保存（如需更换请重新输入）",
      testAction: "测试连接",
      testingAction: "正在测试…",
      testOk: "连接成功，WebDAV 目录可正常访问。",
      saveAction: "保存并启用 WebDAV",
      updateAction: "更新 WebDAV 设置",
      forgetPassword: "清除凭据",
      forgetConfirm: "确认清除",
      activeBadge: "正在使用",
    },
    lan: lanZhCN,
    hint: "每台设备只写自己的文件，首次并入前会自动在本地留一份备份。",
    footnote: "请新建专用子目录来同步，别把数据文件夹 ~/.fuyu 直接放进网盘。",
  },
  encryption: encryptionZhCN,
  guide: {
    groupTitle: "设置跨设备同步",
    methodTitle: "选同步方式",
    methodHint: "同步文件夹（网盘、Syncthing、NAS 的文件夹）、WebDAV，或同一网络里两台电脑直连",
    folderTitle: "选一个文件夹",
    folderHint: "选一个空文件夹，或者另一台电脑选过的那个文件夹",
    webdavTitle: "填 WebDAV",
    webdavHint: "服务器目录、账号和应用密码，测试通过后保存",
    lanTitle: "和另一台电脑配对",
    lanHint: "两台都打开局域网直连，一台显示配对码，另一台输入",
    encryptionTitle: "要不要端到端加密",
    encryptionHint: "网盘看不到内容；忘了口令又没留恢复密钥就找不回来。打开的话，设好同步后接着设口令",
    later: "设好后在这里选同步什么",
  },
  categories: {
    groupTitle: "同步什么",
    footnote: "所有凭据与 API 密钥、普通剪贴板历史和图片、截图文件、文件中转及窗口位置/快捷键等本机项永不离开本机。",
    states: {
      off: "已关闭",
      waiting: "等待同步",
      ok: "已同步",
      notReady: "暂未就绪",
      newerVersion: "需升级版本",
      needsConfirm: "等待确认",
      error: "出错",
    },
    items: {
      todos: {
        title: "待办、每日笔记与归档",
        description: "按条合并待办与项目标签；同一天的每日笔记若两端同时改动会保留冲突副本。",
        hint: "按条合并，同一天两边都改留冲突副本",
      },
      snippets: {
        title: "常用短语",
        description: "剪贴板里的常用语与 AI 提示词模板。",
        hint: "常用语和 AI 提示词模板",
      },
      links: {
        title: "链接书签",
        description: "剪贴板收藏的常用网址与排列顺序。",
        hint: "收藏的网址和顺序",
      },
      settings: {
        title: "通用与功能设置",
        description: "按白名单同步配色、行为与功能偏好；各功能总开关仅在首次并入时带入。",
        hint: "按白名单同步配色、行为和偏好",
      },
      presets: {
        title: "我的主题预设",
        description: "已保存的外观样式预设（自动剔除显示器与尺寸等设备字段）。",
        hint: "去掉显示器、尺寸这些本机的字段",
      },
      clipFavorites: {
        title: "剪贴板收藏（仅文字）",
        description: "默认关闭：仅按正文哈希去重合并已收藏的纯文本与备注；打码、密钥特征、隐私排除格式及图片均留在本机。",
        hint: "只同步收藏的纯文本，图片和打码的留在本机",
      },
      pluginSecrets: {
        title: "插件密钥",
        description: "默认关闭：插件存在系统凭据里的 API Key、令牌，开了端到端加密才同步，用同步加密口令加密后上传。",
        hint: "只在开了端到端加密时同步，经同步加密口令加密",
      },
    },
    needsEncryption: "先在下面打开端到端加密才能同步插件密钥",
  },
  optional: {
    groupTitle: "可选同步",
    footnote: "以上分组涉及本机硬件、外部服务或插件环境差异，默认关闭；开启后仅在同样开启该组的电脑之间合并。",
    summary: (on, total) => (on === 0 ? `都没开（共 ${total} 项）` : `已开 ${on} 项（共 ${total} 项）`),
    items: {
      translationProvider: {
        title: "AI 服务与模型选择",
        description: "默认关闭：API 密钥各台单独保存，且本地模型地址（如 Ollama）在另一台电脑上往往不可用。",
      },
      screenshotCapture: {
        title: "PrtSc 接管与录屏参数",
        description: "默认关闭：键盘布局、麦克风与系统声音捕获能力因电脑和系统而异。",
      },
      agentSoundOutput: {
        title: "Agent 提示音量与音效包",
        description: "默认关闭：外放/耳机音量习惯不同，且自定义音效包可能未在另一台电脑安装。",
      },
      agentPushDelivery: {
        title: "手机推送开关与通道",
        description: "默认关闭：多台电脑同时开启推送会导致同一条提醒重复发到手机。",
      },
      qqMail: {
        title: "邮箱账号列表（不含密码）",
        description: "默认关闭：授权码保存在本机钥匙串中，同步过去后仍需在当地重新授权登录。",
      },
      collapsedItems: {
        title: "收起的岛项目、展开页面的顺序和自定义面板",
        description: "默认关闭：收起的岛和展开页面可能包含仅在某一台电脑安装的第三方插件或平台专属项。",
      },
    },
  },
  devices: {
    groupTitle: "已连接的设备",
    empty: "暂无同步设备记录",
    emptyHint: "完成第一次同步后，写过该同步目录的电脑会列在这里。",
    thisDevice: "本机",
    stale: "超过 180 天未活跃",
    platforms: {
      windows: "Windows",
      macos: "macOS",
      linux: "Linux",
    },
    meta: (platform, version, time) => `${platform} · v${version} · 上次同步 ${time}`,
  },
  help: {
    groupTitle: "配置指南",
    footnote: "多台电脑之间只需指向同一个 WebDAV 目录、云盘同步目录或局域网共享目录即可协同工作。",
    items: {
      nutstoreWebdav: {
        title: "坚果云 WebDAV（应用密码）",
        description: "登录坚果云网页版 → 账户信息 → 安全选项 → 第三方应用管理 → 添加应用密码（不能填登录密码）；先在坚果云新建同步文件夹（或用「我的坚果云」），地址填 https://dav.jianguoyun.com/dav/我的坚果云/。",
      },
      nextcloudWebdav: {
        title: "Nextcloud WebDAV",
        description: "地址填 https://你的域名/remote.php/dav/files/你的用户名/Fuyu/（请勿使用旧版 /remote.php/webdav）；开启两步验证时请在「设置 → 安全 → 设备与会话」中生成专用应用密码。",
      },
      synologyWebdav: {
        title: "群晖 Synology WebDAV",
        description: "在套件中心安装启用 WebDAV Server（默认 HTTPS 5006、局域网 HTTP 5005），确认账号有对应共享文件夹读写权限与 WebDAV 应用权限，地址填 https://NAS地址:5006/共享文件夹/Fuyu/。",
      },
      cloudDrive: {
        title: "OneDrive / iCloud Drive",
        description: "在网盘里新建一个文件夹（如 Sync/Fuyu），在各台电脑上都选中它即可；按需下载的占位文件会在同步时自动拉取。",
      },
      nutstore: {
        title: "坚果云桌面同步盘",
        description: "若已安装坚果云桌面客户端，也可直接用「同步文件夹」方式在 Windows 与 Mac 上选中同一个本地同步目录。",
      },
      syncthing: {
        title: "Syncthing 局域网/跨网同步",
        description: "共享同一个文件夹给多台设备，浮屿会自动忽略 .sync-conflict 与临时文件，按条无锁合并。",
      },
      nas: {
        title: "NAS / SMB 局域网共享",
        description: "挂载群晖或飞牛等 SMB 共享目录后选中；外出未挂载共享盘时会自动跳过当轮同步，回来后继续。",
      },
    },
  },
};

export const en: SyncText = {
  status: {
    groupTitle: "Sync status",
    syncNow: "Sync now",
    syncingAction: "Syncing…",
    neverSynced: "Never synced yet",
    lastSynced: (time) => `Last synced: ${time}`,
    skippedFiles: (count) => `Skipped ${count} unreadable remote file(s); will retry next round`,
    devices: (count) => (count === 1 ? "1 device" : `${count} devices`),
    encrypted: "Encrypted",
    notEncrypted: "Not encrypted",
    lanLink: "Local network link, encrypted in transit",
    manage: "Change…",
    manageDone: "Done",
    phases: {
      off: {
        headline: "Cross-device sync is off",
        hint: "Choose a sync folder or configure WebDAV to merge todos, snippets, bookmarks and general settings item-by-item across your computers.",
      },
      idle: {
        headline: "Sync is ready",
        hint: "Local edits push after 5 seconds; remote updates pull every 5 minutes and when you open this page.",
      },
      syncing: {
        headline: "Merging across devices…",
        hint: "Reading device records and merging item-by-item with hybrid logical clocks.",
      },
      folderMissing: {
        headline: "Sync folder is temporarily unavailable",
        hint: "The cloud drive or network share isn't mounted right now. This round was skipped safely without deleting anything.",
      },
      needsConfirm: {
        headline: "Paused to confirm a large deletion",
        hint: "Sync stopped before writing to protect your local items from an accidental wipe.",
      },
      newerVersion: {
        headline: "Remote data uses a newer format",
        hint: "Another computer is running a newer version of Fuyu. Update Fuyu on this computer to resume syncing that category.",
      },
      locked: {
        headline: "Remote sync is encrypted — unlock to continue",
        hint: "Enter your sync passphrase or recovery key under End-to-end encryption below to merge on this computer.",
      },
      error: {
        headline: "Last sync didn't finish",
        hint: "Check folder permissions or your sync client and try again.",
      },
    },
    webdavUnavailable: {
      headline: "WebDAV server is temporarily unreachable",
      hint: "Offline, rate-limited or server busy. This round was skipped safely and will resume automatically.",
    },
    webdavError: {
      headline: "Last WebDAV sync didn't finish",
      hint: "Check your WebDAV URL, username and app password, then try again.",
    },
  },
  confirm: {
    title: "Confirm deletions",
    manyDeletions: (category, removed, total) => `Merging remote changes will remove ${removed} of ${total} items in ${category}.`,
    remoteCleared: "Device records in the remote sync folder were cleared or moved.",
    hint: "If you intentionally cleared those items on another computer, click Confirm & continue. If a cloud drive is still syncing or you picked the wrong folder, switch folders or wait first.",
    approve: "Confirm & continue",
    stopSync: "Stop sync",
    encryptionRemovedTitle: "Stopped: encryption information does not match",
    encryptionRemoved: "This sync location was encrypted, or encrypted files are there, but the file that describes the encryption (meta.json) is missing or says it is not encrypted. Sync stopped so that nothing is uploaded unencrypted. Nothing is written there or merged from it until you confirm.",
    encryptionRemovedHint: "If you just connected, or just turned on end-to-end encryption on another computer, your cloud drive may still be downloading: let it finish, and you will be asked for the passphrase instead. Otherwise, either you turned off end-to-end encryption on another computer, or meta.json is gone, for example because the folder was emptied or replaced. If you turned it off, choose Continue unencrypted: content from this computer is then written there unencrypted, and remaining encrypted files are skipped. If not, choose Stop sync and check the files and who can change this folder or account. Reconnecting asks again and uploads nothing until you choose. To encrypt again: if the folder is empty, turn it on under End-to-end encryption; if encrypted files are still there, restore meta.json first, or delete the fuyu-sync folder and then turn it on.",
    encryptionRemovedApprove: "Continue unencrypted",
  },
  backend: {
    groupTitle: "Sync method",
    methodLabel: "Transport",
    methods: {
      folder: "Sync folder",
      webdav: "WebDAV",
      lan: "LAN",
    },
    folderTitle: "Sync folder",
    folderUnset: "Not selected (pick an empty folder or an existing parent folder containing fuyu-sync)",
    folderPickerTitle: "Choose sync folder",
    chooseFolder: "Choose folder…",
    changeFolder: "Change…",
    revealFolder: "Show in folder",
    stopSync: "Stop sync",
    stopConfirm: "Confirm stop",
    stopCancel: "Cancel",
    webdav: {
      urlLabel: "Server folder URL",
      urlHint: "Use https:// for remote servers (http:// is allowed on LAN NAS) and point to a subfolder",
      httpWarning: "http:// is not encrypted: anyone on the same network can see the user name, password and any sync data without end-to-end encryption. Use https when you can.",
      urlPlaceholder: "https://dav.jianguoyun.com/dav/MySync/",
      usernameLabel: "Username",
      usernamePlaceholder: "Account email or NAS username",
      passwordLabel: "App password",
      passwordHint: "Stored only in this computer's keychain / credential manager and never synced",
      passwordSavedHint: "Stored in this computer's keychain; leave blank to keep using it for the same URL and username",
      passwordPlaceholder: "Enter dedicated app password",
      passwordSavedPlaceholder: "Saved (enter a new one to replace)",
      testAction: "Test connection",
      testingAction: "Testing…",
      testOk: "Connected — WebDAV folder is reachable.",
      saveAction: "Save & enable WebDAV",
      updateAction: "Update WebDAV settings",
      forgetPassword: "Clear credentials",
      forgetConfirm: "Confirm clear",
      activeBadge: "Active",
    },
    lan: lanEn,
    hint: "Each device writes only its own files, and a local backup is created automatically before the first merge.",
    footnote: "Sync into a dedicated subfolder; never put the data folder ~/.fuyu itself in a cloud drive.",
  },
  encryption: encryptionEn,
  guide: {
    groupTitle: "Set up cross-device sync",
    methodTitle: "Choose how to sync",
    methodHint: "A synced folder (cloud drive, Syncthing, NAS), WebDAV, or two computers on the same network",
    folderTitle: "Choose a folder",
    folderHint: "Pick an empty folder, or the folder your other computer picked",
    webdavTitle: "Connect WebDAV",
    webdavHint: "Server folder, account and app password; test, then save",
    lanTitle: "Pair with another computer",
    lanHint: "Turn on the local network link on both, show a code on one and type it on the other",
    encryptionTitle: "End-to-end encryption?",
    encryptionHint: "Your cloud provider can't read your data; a forgotten passphrase without the recovery key can't be recovered. If on, you'll set the passphrase right after",
    later: "Once set up, choose what to sync here",
  },
  categories: {
    groupTitle: "What to sync",
    footnote: "Credentials, API keys, regular clipboard history and images, screenshots, the file shelf, and machine-specific layout or shortcuts never leave this computer.",
    states: {
      off: "Off",
      waiting: "Waiting",
      ok: "Synced",
      notReady: "Not ready",
      newerVersion: "Update needed",
      needsConfirm: "Needs confirm",
      error: "Error",
    },
    items: {
      todos: {
        title: "Todos, daily notes and archive",
        description: "Merges todos and project tags item-by-item; keeps a conflict copy if both computers edit the same day's note.",
        hint: "Merged item by item; same-day edits keep a conflict copy",
      },
      snippets: {
        title: "Snippets",
        description: "Saved clipboard phrases and AI prompt templates.",
        hint: "Phrases and AI prompt templates",
      },
      links: {
        title: "Link bookmarks",
        description: "Saved websites in the clipboard window and their order.",
        hint: "Saved websites and their order",
      },
      settings: {
        title: "General and feature settings",
        description: "Syncs allowlisted theme, behavior and feature preferences; feature master switches copy only on first merge.",
        hint: "Allowlisted theme, behavior and preferences",
      },
      presets: {
        title: "Saved themes",
        description: "Style presets with monitor and size fields stripped per machine.",
        hint: "Without per-machine monitor and size fields",
      },
      clipFavorites: {
        title: "Clipboard favorites (text only)",
        description: "Off by default: deduplicates favorited text entries by content hash; masked, secret, private-format and image entries stay local.",
        hint: "Favorited text only; images and masked items stay local",
      },
      pluginSecrets: {
        title: "Plugin secrets",
        description: "Off by default: the API keys and tokens plugins keep in the system credential store sync only with end-to-end encryption on, sealed with your sync passphrase.",
        hint: "Only with end-to-end encryption, sealed with your sync passphrase",
      },
    },
    needsEncryption: "Turn on end-to-end encryption below to sync plugin secrets",
  },
  optional: {
    groupTitle: "Optional sync",
    footnote: "These groups depend on local hardware, credentials or installed plugins, so they stay off by default and sync only between computers where you turn them on.",
    summary: (on, total) => (on === 0 ? `None on (${total} in all)` : `${on} of ${total} on`),
    items: {
      translationProvider: {
        title: "AI service and models",
        description: "Off by default: API keys stay local, and custom endpoints like local Ollama rarely work on another machine.",
      },
      screenshotCapture: {
        title: "PrtSc capture and recording options",
        description: "Off by default: keyboard keys, microphones and system audio capture differ across machines and OSes.",
      },
      agentSoundOutput: {
        title: "Agent sound volume and sound pack",
        description: "Off by default: speaker levels vary by machine, and custom sound packs may not be installed elsewhere.",
      },
      agentPushDelivery: {
        title: "Mobile push switch and channel",
        description: "Off by default: turning push on across multiple computers can send duplicate alerts.",
      },
      qqMail: {
        title: "Mail accounts (without passwords)",
        description: "Off by default: app passwords stay in each computer's keychain, so accounts still need sign-in there.",
      },
      collapsedItems: {
        title: "Collapsed bar items, page order and custom panels",
        description: "Off by default: the bar and the pages can include plugins or items only available on one computer.",
      },
    },
  },
  devices: {
    groupTitle: "Synced devices",
    empty: "No synced devices yet",
    emptyHint: "Computers that sync with this target appear here after the first round.",
    thisDevice: "This computer",
    stale: "Inactive 180+ days",
    platforms: {
      windows: "Windows",
      macos: "macOS",
      linux: "Linux",
    },
    meta: (platform, version, time) => `${platform} · v${version} · Last synced ${time}`,
  },
  help: {
    groupTitle: "Setup guides",
    footnote: "Point Fuyu on each computer at the same WebDAV folder, cloud-synced folder or network share.",
    items: {
      nutstoreWebdav: {
        title: "Nutstore WebDAV (app password)",
        description: "On Nutstore Web, open Account Info → Security → Third-Party App Management → Add App Password (never your login password). Create or pick a sync folder first and enter https://dav.jianguoyun.com/dav/MySync/ (not bare /dav/).",
      },
      nextcloudWebdav: {
        title: "Nextcloud WebDAV",
        description: "Use https://your-domain/remote.php/dav/files/YOUR_USER/Fuyu/ (avoid legacy /remote.php/webdav). If 2FA is enabled, generate an app password under Settings → Security → Devices & sessions.",
      },
      synologyWebdav: {
        title: "Synology NAS WebDAV",
        description: "Install and enable WebDAV Server in Package Center (HTTPS 5006 by default, LAN HTTP 5005), grant read/write folder and WebDAV app permissions, and enter https://NAS:5006/SharedFolder/Fuyu/.",
      },
      cloudDrive: {
        title: "OneDrive / iCloud Drive",
        description: "Create a dedicated folder (such as Sync/Fuyu) inside your cloud drive and select it on each computer.",
      },
      nutstore: {
        title: "Nutstore sync folder",
        description: "If you run the Nutstore desktop client, you can also pick the local synced folder under Sync folder mode.",
      },
      syncthing: {
        title: "Syncthing",
        description: "Share one folder across devices; Fuyu ignores .sync-conflict and temporary files automatically.",
      },
      nas: {
        title: "NAS / SMB share",
        description: "Select a mounted SMB folder; rounds skip safely while unmounted away from home and resume when reconnected.",
      },
    },
  },
};
