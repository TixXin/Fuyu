import type { Browser } from "./model.ts";

export type Locale = "zh-CN" | "en";

type Text = {
  title: string;
  placeholder: string;
  open: string;
  details: string;
  copyUrl: string;
  copyMarkdown: string;
  browser: string;
  folder: string;
  added: string;
  link: string;
  empty: string;
  noMatch: string;
  noBrowser: string;
  noBrowserHint: string;
  needsUpdate: string;
  browsers: Record<Browser, string>;
};

export const TEXT: Readonly<Record<Locale, Text>> = {
  "zh-CN": {
    title: "书签",
    placeholder: "搜标题、网址或文件夹",
    open: "在浏览器里打开",
    details: "查看详情",
    copyUrl: "复制链接",
    copyMarkdown: "复制为 Markdown 链接",
    browser: "浏览器",
    folder: "文件夹",
    added: "添加于",
    link: "链接",
    empty: "书签栏是空的",
    noMatch: "没有匹配的书签",
    noBrowser: "没找到浏览器书签",
    noBrowserHint: "支持 Chrome、Edge 和 Brave；装好并登录过浏览器后再打开这里",
    needsUpdate: "要浮屿 0.3.17-beta.6 或更新版本才能在统一搜索里搜书签",
    browsers: { chrome: "Chrome", edge: "Edge", brave: "Brave" },
  },
  en: {
    title: "Bookmarks",
    placeholder: "Search titles, links or folders",
    open: "Open in browser",
    details: "Show details",
    copyUrl: "Copy link",
    copyMarkdown: "Copy as Markdown link",
    browser: "Browser",
    folder: "Folder",
    added: "Added",
    link: "Link",
    empty: "No bookmarks yet",
    noMatch: "No bookmarks match",
    noBrowser: "No browser bookmarks found",
    noBrowserHint: "Chrome, Edge and Brave are supported; open this again once one of them is set up",
    needsUpdate: "Searching bookmarks in the quick panel needs Fuyu 0.3.17-beta.6 or later",
    browsers: { chrome: "Chrome", edge: "Edge", brave: "Brave" },
  },
};

export const COMMAND_TITLE = { "zh-CN": "搜索书签", en: "Search bookmarks" };
