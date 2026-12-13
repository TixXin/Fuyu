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
  notificationsTitle: "系统通知",
  notificationsDescription: "它可以发系统通知，你点了通知或上面的按钮，它会知道。默认开启。",
  on: "已开启",
  off: "已关闭",
  turnOff: "关闭",
  turnOn: "开启",
  linksTitle: "从外面打开的链接",
  linksDescription: "你允许过别的应用和网页用链接打开这个插件，之后的链接不再询问。收回后下次会再问一次。",
  linksAllowed: "已允许",
  revoke: "收回",
};

export const enPluginNotifications: PluginNotificationsText = {
  heading: "Notifications and links",
  experimental: "Experimental",
  notificationsTitle: "System notifications",
  notificationsDescription: "It can show system notifications, and knows when you click one or its buttons. On by default.",
  on: "On",
  off: "Off",
  turnOff: "Turn off",
  turnOn: "Turn on",
  linksTitle: "Links from outside",
  linksDescription: "You allowed other apps and web pages to open this plugin with a link, so later links open without asking. Take it back to be asked again next time.",
  linksAllowed: "Allowed",
  revoke: "Take back",
};
