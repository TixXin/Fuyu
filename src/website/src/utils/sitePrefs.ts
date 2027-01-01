import type { Lang } from "../data/siteData";

export type VisitorOs = "windows" | "macos";

const LANG_STORAGE_KEY = "fuyu-site-lang";

export function detectInitialLang(): Lang {
  if (typeof window === "undefined") return "zh";
  const params = new URLSearchParams(window.location.search);
  const queryLang = params.get("lang");
  if (queryLang === "en" || queryLang === "zh") return queryLang;

  const pathname = window.location.pathname.toLowerCase();
  if (pathname === "/en/privacy" || pathname.startsWith("/en/privacy/")) return "en";
  if (pathname === "/zh/privacy" || pathname.startsWith("/zh/privacy/")) return "zh";

  try {
    const saved = window.localStorage.getItem(LANG_STORAGE_KEY);
    if (saved === "zh" || saved === "en") return saved;
  } catch {
  }

  const langs = (navigator.languages?.length ? navigator.languages : [navigator.language || ""]).map((l) =>
    l.toLowerCase(),
  );
  const zhIdx = langs.findIndex((l) => l.startsWith("zh"));
  const enIdx = langs.findIndex((l) => l.startsWith("en"));
  if (zhIdx !== -1 && (enIdx === -1 || zhIdx <= enIdx)) return "zh";
  if (enIdx !== -1) return "en";
  return "zh";
}

export function isPrivacyPath(): boolean {
  if (typeof window === "undefined") return false;
  return /^\/(?:(?:zh|en)\/)?privacy\/?$/i.test(window.location.pathname);
}

export function syncPrivacyMeta(lang: Lang, title: string, description: string): void {
  if (typeof document === "undefined") return;
  document.documentElement.lang = lang === "zh" ? "zh-CN" : "en";
  document.title = title;
  const metaDesc = document.querySelector('meta[name="description"]');
  if (metaDesc) metaDesc.setAttribute("content", description);
}

export function persistLang(lang: Lang): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(LANG_STORAGE_KEY, lang);
  } catch {
  }
}

export function syncDocumentMeta(lang: Lang): void {
  if (typeof document === "undefined") return;
  document.documentElement.lang = lang === "zh" ? "zh-CN" : "en";
  document.title =
    lang === "zh"
      ? "浮屿 Fuyu · Windows 和 macOS 上的桌面灵动岛"
      : "Fuyu · Lightweight Desktop Island for Windows & macOS";
}

export function detectVisitorOs(): VisitorOs {
  if (typeof navigator === "undefined") return "windows";
  const uaData = (navigator as Navigator & { userAgentData?: { platform?: string } }).userAgentData;
  const platform = (uaData?.platform || navigator.platform || navigator.userAgent || "").toLowerCase();
  if (platform.includes("mac") || platform.includes("darwin")) return "macos";
  return "windows";
}

export function getSiteUrl(lang: Lang, path: string): string {
  const clean = path.startsWith("/") ? path : `/${path}`;
  return lang === "zh" ? `https://fuyu.tix.xin/zh${clean}` : `https://fuyu.tix.xin${clean}`;
}
