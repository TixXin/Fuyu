import type { BalanceParts, BalanceState } from "../../lib/agent-usage/types";

export type WorkbuddyBalanceText = {
  title: string;
  unit: string;
  unlimited: string;
  edition: string;
  left: (value: string) => string;
  leftShort: (value: string) => string;
  used: (value: string) => string;
  usedWeek: (value: string) => string;
  usedOf: (total: string) => string;
  readAt: (time: string) => string;
  parts: Record<keyof BalanceParts, (value: string) => string>;
  brief: Record<BalanceState, string>;
  missing: Record<BalanceState, string>;
  via: string;
  openSettings: string;
  settings: { title: string; toggle: string; description: string; unsaved: string };
};

export const workbuddyBalanceZhCN: WorkbuddyBalanceText = {
  title: "可用积分",
  unit: "可用积分",
  unlimited: "不限额",
  edition: "国内版",
  left: (value) => `可用积分 ${value}`,
  leftShort: (value) => `可用 ${value}`,
  used: (value) => `已用 ${value}`,
  usedWeek: (value) => `7 天已用 ${value}`,
  usedOf: (total) => `已用（共 ${total}）`,
  readAt: (time) => `${time} 的结果`,
  parts: { base: (value) => `基础 ${value}`, gift: (value) => `赠送 ${value}`, purchased: (value) => `购买 ${value}`, reward: (value) => `奖励 ${value}` },
  brief: {
    ready: "暂时读不到",
    saved: "还没刷新",
    notRunning: "WorkBuddy 没开",
    notConnected: "开着但没连上",
    signedOut: "没登录",
    accessDenied: "连不上",
    rateLimited: "稍后再查",
    unrecognized: "暂时读不到",
    untrusted: "已停止连接",
    unreported: "没给出积分",
    failed: "暂时读不到",
  },
  missing: {
    ready: "暂时读不到可用积分",
    saved: "还没读到可用积分",
    notRunning: "打开 WorkBuddy 后可显示可用积分",
    notConnected: "WorkBuddy 开着，但浮屿没连上它，暂时读不到可用积分",
    signedOut: "看可用积分请先在 WorkBuddy 里登录",
    accessDenied: "WorkBuddy 可能正以管理员身份运行，浮屿连不上",
    rateLimited: "WorkBuddy 说查得太频繁，过一会儿再查可用积分",
    unrecognized: "WorkBuddy 更新后暂时读不到可用积分",
    untrusted: "没能确认对方是你自己的 WorkBuddy，已停止连接",
    unreported: "WorkBuddy 没有给出可用积分",
    failed: "暂时读不到可用积分",
  },
  via: "通过本机的 WorkBuddy 读取，可在设置里关掉",
  openSettings: "去设置",
  settings: {
    title: "WorkBuddy 可用积分",
    toggle: "显示 WorkBuddy 可用积分",
    description: "通过本机的 WorkBuddy 国内版查剩余积分。浮屿会读 WorkBuddy 留在本机的连接密钥，只用来查积分，不保存、不外传；不读取你的登录令牌。上次的积分数和读到的时间会在这台电脑上存一份，重启后先显示它，超过 24 小时不再用；配对过手机的话，会发到手机上加密存一份；你装的插件里，能读用量的也看得到这个数。这不是 WorkBuddy 公开的接口，它更新后可能失效；也可能不符合它的用户协议，最重可能封号甚至注销账号，目前没查到有人因为只查积分被处理。默认开，在这里关掉后立刻不再连接，存的那份也删掉。国际版不读。",
    unsaved: "开关没有改成。多半是 plugins.yml 里 claude-usage 那一段写坏了，或把设置写成了一行：改成每项一行，再回来点一次。",
  },
};

export const workbuddyBalanceEn: WorkbuddyBalanceText = {
  title: "Credits left",
  unit: "left",
  unlimited: "Unlimited",
  edition: "China edition",
  left: (value) => `Credits left: ${value}`,
  leftShort: (value) => `${value} left`,
  used: (value) => `${value} used`,
  usedWeek: (value) => `${value} used in 7d`,
  usedOf: (total) => `Used (of ${total})`,
  readAt: (time) => `as of ${time}`,
  parts: { base: (value) => `plan ${value}`, gift: (value) => `gift ${value}`, purchased: (value) => `bought ${value}`, reward: (value) => `rewards ${value}` },
  brief: {
    ready: "Not available",
    saved: "Not refreshed yet",
    notRunning: "WorkBuddy is closed",
    notConnected: "Open, not connected",
    signedOut: "Signed out",
    accessDenied: "Can't connect",
    rateLimited: "Try later",
    unrecognized: "Not available",
    untrusted: "Disconnected",
    unreported: "Not reported",
    failed: "Not available",
  },
  missing: {
    ready: "Credits left are not available right now",
    saved: "The credits left have not been read yet",
    notRunning: "Open WorkBuddy to see the credits left",
    notConnected: "WorkBuddy is open, but Fuyu can't connect to it, so the credits left are not available right now",
    signedOut: "Sign in to WorkBuddy to see the credits left",
    accessDenied: "WorkBuddy may be running as administrator, so Fuyu can't connect to it",
    rateLimited: "WorkBuddy asked to slow down; the credits left are checked again later",
    unrecognized: "The credits left can't be read after a WorkBuddy update",
    untrusted: "Fuyu could not confirm this is your own WorkBuddy and stopped connecting",
    unreported: "WorkBuddy did not report the credits left",
    failed: "Credits left are not available right now",
  },
  via: "Read through WorkBuddy on this computer; you can turn it off in settings",
  openSettings: "Open settings",
  settings: {
    title: "WorkBuddy credits left",
    toggle: "Show WorkBuddy credits left",
    description: "Asks the WorkBuddy (China edition) on this computer how many credits are left. Fuyu reads the connection key WorkBuddy keeps on this computer, uses it only for this, and never saves it or sends it elsewhere; your sign-in token is not read. The last amounts and the time they were read are kept on this computer, shown first after a restart and not used once they are 24 hours old; if you paired a phone, it is sent there and kept encrypted, and plugins you installed that can read your usage see this number too. This is not a public WorkBuddy interface: an update may break it. It may also not comply with WorkBuddy's terms, and in the worst case the account could be banned or even deleted; we have found no case of anyone being penalized just for checking credits. On by default; turning it off here disconnects at once and deletes the kept copy. The global edition is not read.",
    unsaved: "The switch was not changed. Most likely the claude-usage entry in plugins.yml is damaged or its settings are written on one line: put each setting on its own line, then try again.",
  },
};
