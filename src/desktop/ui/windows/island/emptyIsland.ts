import type { WelcomeKind } from "../onboarding/storage.ts";

export function isEmptyIslandState(options: {
  widgetCount: number;
  pageIds: readonly string[];
  homePageId: string;
}): boolean {
  if (options.widgetCount > 0) return false;
  return options.pageIds.every((id) => id === options.homePageId);
}

export function resolveEmptyIslandGreeting(options: {
  firstRun: boolean;
  isEmptyIsland: boolean;
  welcome: WelcomeKind | null;
  dismissed: boolean;
}): { kind: WelcomeKind } | null {
  if (options.welcome) return { kind: options.welcome };
  if (options.firstRun && options.isEmptyIsland && !options.dismissed) return { kind: "hello" };
  return null;
}

export function formatCollapsedGreeting(title: string, body: string): string {
  const left = title.trim();
  const right = body.trim();
  if (left && right) return `${left} · ${right}`;
  return left || right;
}
