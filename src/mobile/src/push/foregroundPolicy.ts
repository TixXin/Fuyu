import { targetFromNotificationData } from "./deepLink.ts";
import { sessionMuteKey } from "./prefs.ts";

export type ViewingTarget = {
  desktopId: string;
  provider: string;
  sessionId: string;
};

export type ForegroundPresentation = {
  shouldShowBanner: boolean;
  shouldShowList: boolean;
  shouldPlaySound: boolean;
  shouldSetBadge: boolean;
};

const SILENT: ForegroundPresentation = {
  shouldShowBanner: false,
  shouldShowList: false,
  shouldPlaySound: false,
  shouldSetBadge: false,
};

const BANNER: ForegroundPresentation = {
  shouldShowBanner: true,
  shouldShowList: false,
  shouldPlaySound: true,
  shouldSetBadge: false,
};

let activeViewingProvider: () => ViewingTarget | null = () => null;

export function setActiveViewingProvider(provider: () => ViewingTarget | null): void {
  activeViewingProvider = provider;
}

export function getActiveViewing(): ViewingTarget | null {
  return activeViewingProvider();
}

export function sameViewingTarget(a: ViewingTarget | null | undefined, b: ViewingTarget | null | undefined): boolean {
  if (!a || !b) return false;
  return a.desktopId === b.desktopId && sessionMuteKey(a.provider, a.sessionId) === sessionMuteKey(b.provider, b.sessionId);
}

export function viewingParamFor(viewing: ViewingTarget | null, desktopId: string): { provider: string; sessionId: string } | null {
  if (!viewing || viewing.desktopId !== desktopId) return null;
  return { provider: viewing.provider, sessionId: viewing.sessionId };
}

export function decideForegroundPresentation(data: unknown, viewing: ViewingTarget | null): ForegroundPresentation {
  if (!viewing) return SILENT;
  const target = targetFromNotificationData(data);
  if (!target) return SILENT;
  if (
    target.provider &&
    target.sessionId &&
    sameViewingTarget(viewing, { desktopId: target.desktopId, provider: target.provider, sessionId: target.sessionId })
  ) {
    return SILENT;
  }
  return BANNER;
}
