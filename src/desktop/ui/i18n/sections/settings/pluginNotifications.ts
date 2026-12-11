export type PluginNotificationsText = {
  heading: string;
  experimental: string;
  notificationsTitle: string;
  notificationsDescription: string;
  on: string;
  off: string;
  turnOff: string;
  turnOn: string;
  linksTitle: string;
  linksDescription: string;
  linksAllowed: string;
  revoke: string;
};

export const zhPluginNotifications: PluginNotificationsText = {
  heading: "通知与链接",
  experimental: "实验",
  notificationsTitle: "系统通知（notifications:show）",
  notificationsDescription: "插件可以发系统通知，带最多 3 个按钮；点通知或按钮会告诉这个插件。默认开启，每分钟最多 20 条。",
  on: "已开启",
  off: "已关闭",
  turnOff: "关闭",
  turnOn: "开启",
  linksTitle: "外部链接（fuyu://plugin/）",
  linksDescription: "你允许过别的应用和网页用链接打开这个插件，之后的链接不再询问。撤销后下次会再问一次。",
  linksAllowed: "已允许",
  revoke: "撤销",
};

export const enPluginNotifications: PluginNotificationsText = {
  heading: "Notifications and links",
  experimental: "Experimental",
  notificationsTitle: "System notifications (notifications:show)",
  notificationsDescription: "The plugin can show system notifications with up to 3 buttons; clicking one tells this plugin. On by default, at most 20 a minute.",
  on: "On",
  off: "Off",
  turnOff: "Turn off",
  turnOn: "Turn on",
  linksTitle: "Links from outside (fuyu://plugin/)",
  linksDescription: "You allowed other apps and web pages to open this plugin with a link, so later links open without asking. Revoke it to be asked again next time.",
  linksAllowed: "Allowed",
  revoke: "Revoke",
};
