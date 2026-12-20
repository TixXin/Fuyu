export type SettingsPermissionsText = {
  title: string;
  hint: string;
  kinds: Record<"accessibility" | "screenRecording", { title: string; description: string }>;
  granted: string;
  missing: string;
  open: string;
  allow: string;
  openAgain: string;
  restartNeeded: string;
  restart: string;
  staleAccessibility: string;
  staleScreenRecording: string;
  keychain: {
    title: string;
    hint: string;
    waiting: (count: number) => string;
    approve: string;
    approving: string;
    progress: (index: number, total: number, what: string) => string;
    label: (what: string) => string;
    items: Record<
      | "translationAddress"
      | "translationKey"
      | "calendar"
      | "mail"
      | "phonePush"
      | "planUsage"
      | "relayBalance"
      | "appleMusic"
      | "networkProxy"
      | "syncWebdav"
      | "syncEncryption"
      | "syncLan"
      | "sync"
      | "plugin"
      | "pluginAccount"
      | "other",
      (detail: string) => string
    >;
  };
};

export const zhCN: SettingsPermissionsText = {
  title: "系统权限",
  hint: "在「系统设置 → 隐私与安全性」里给浮屿打开。屏幕录制授权后要重开浮屿才生效。从旧版升级后如果开关已开但仍显示未允许，通常是旧签名的授权条目残留：请在系统设置里选中浮屿点左下角「−」删掉再点「+」重新添加，或在终端手动执行 tccutil reset Accessibility com.tixxin.fuyu 与 tccutil reset ScreenCapture com.tixxin.fuyu 重置浮屿授权后重新允许。",
  kinds: {
    accessibility: { title: "辅助功能", description: "剪贴板贴回原来的窗口、划词翻译读选中的文字、读 QQ 和微信的未读数。" },
    screenRecording: { title: "屏幕录制", description: "截图、贴图和长截图。" },
  },
  granted: "已允许",
  missing: "未允许",
  open: "打开系统设置",
  allow: "去允许",
  openAgain: "再打开设置",
  restartNeeded: "打开开关后，重开浮屿才生效",
  restart: "重开浮屿",
  staleAccessibility: "未允许。若系统设置里开关已开，请选中浮屿点左下角「−」删掉旧条目，再点「+」重新添加。",
  staleScreenRecording: "重开后仍未允许。若系统设置里开关已开，请选中浮屿点左下角「−」删掉旧条目，点「+」重新添加后再重开浮屿。",
  keychain: {
    title: "钥匙串",
    hint: "API Key、邮箱授权码、同步密码等存在钥匙串里，系统对话框里的名字（如「浮屿 · 翻译 · DeepSeek 的 API Key」）说明这一条是做什么的。浮屿换了签名（例如更新后）会逐条重新询问。点「一键授权」后每条弹一次系统对话框，输入登录密码再点「始终允许」，以后就不再弹。",
    waiting: (count) => `${count} 条需要授权`,
    approve: "一键授权",
    approving: "授权中…",
    progress: (index, total, what) => `第 ${index}/${total} 条：${what}。在系统对话框里点「始终允许」`,
    label: (what) => `浮屿 · ${what}`,
    items: {
      translationAddress: () => "翻译 · 自定义服务的地址",
      translationKey: (service) => `翻译 · ${service} 的 API Key`,
      calendar: () => "日历 · 订阅链接或 CalDAV 密码",
      mail: (email) => `邮件 · ${email} 的授权码`,
      phonePush: () => "手机推送 · Bark 设备码",
      planUsage: (service) => `套餐用量 · ${service} 的 API Key`,
      relayBalance: (service) => `中转站余额 · ${service} 的 Key`,
      appleMusic: () => "歌词 · Apple Music 令牌",
      networkProxy: () => "网络代理 · 代理密码",
      syncWebdav: () => "同步 · WebDAV 密码",
      syncEncryption: () => "同步 · 端到端加密的数据密钥",
      syncLan: () => "同步 · 局域网直连的设备身份",
      sync: () => "同步 · 凭据",
      plugin: (plugin) => `插件 ${plugin} 保存的密钥`,
      pluginAccount: (plugin) => `插件 ${plugin} 的登录令牌`,
      other: (name) => `其他 · ${name}`,
    },
  },
};

export const en: SettingsPermissionsText = {
  title: "System permissions",
  hint: "Turn these on for Fuyu in System Settings > Privacy & Security. Screen Recording takes effect after Fuyu restarts. If a switch is already on after upgrading from an older version yet Fuyu still shows Not allowed, an old-signature entry is likely left over: select Fuyu in System Settings, click \"−\" to remove it, then click \"+\" to add it again, or manually reset only Fuyu's entries in Terminal with tccutil reset Accessibility com.tixxin.fuyu and tccutil reset ScreenCapture com.tixxin.fuyu.",
  kinds: {
    accessibility: { title: "Accessibility", description: "Pasting clipboard items back, reading selected text for translation, and QQ and WeChat unread counts." },
    screenRecording: { title: "Screen Recording", description: "Screenshots, pins and long screenshots." },
  },
  granted: "Allowed",
  missing: "Not allowed",
  open: "Open System Settings",
  allow: "Allow",
  openAgain: "Open Settings again",
  restartNeeded: "After you turn it on, restart Fuyu for it to work",
  restart: "Restart Fuyu",
  staleAccessibility: "Not allowed. If the switch is already on in System Settings, select Fuyu, click \"−\" to remove the old entry, then click \"+\" to add it again.",
  staleScreenRecording: "Still not allowed after restart. If the switch is already on in System Settings, select Fuyu, click \"−\" to remove the old entry, click \"+\" to add it again, then restart Fuyu.",
  keychain: {
    title: "Keychain",
    hint: "API keys, mail app passwords and sync passwords are kept in the keychain; the name in the system dialog (such as \"Fuyu · Translation · DeepSeek API key\") says what each one is for. After Fuyu's signature changes (for example after an update), macOS asks again for each one. Approve all shows one system dialog per item: enter your login password and choose Always Allow so it stops asking.",
    waiting: (count) => (count === 1 ? "1 item needs approval" : `${count} items need approval`),
    approve: "Approve all",
    approving: "Approving…",
    progress: (index, total, what) => `${index} of ${total}: ${what}. Choose Always Allow in the system dialog`,
    label: (what) => `Fuyu · ${what}`,
    items: {
      translationAddress: () => "Translation · custom service address",
      translationKey: (service) => `Translation · ${service} API key`,
      calendar: () => "Calendar · subscription link or CalDAV password",
      mail: (email) => `Mail · app password for ${email}`,
      phonePush: () => "Phone push · Bark device key",
      planUsage: (service) => `Plan usage · ${service} API key`,
      relayBalance: (service) => `Relay balance · ${service} key`,
      appleMusic: () => "Lyrics · Apple Music token",
      networkProxy: () => "Network proxy · proxy password",
      syncWebdav: () => "Sync · WebDAV password",
      syncEncryption: () => "Sync · end-to-end encryption key",
      syncLan: () => "Sync · LAN device identity",
      sync: () => "Sync · credential",
      plugin: (plugin) => `Secret saved by plugin ${plugin}`,
      pluginAccount: (plugin) => `Sign-in token of plugin ${plugin}`,
      other: (name) => `Other · ${name}`,
    },
  },
};
