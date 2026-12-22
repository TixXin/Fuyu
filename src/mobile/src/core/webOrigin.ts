export const SHARED_SITE_HOSTS: readonly string[] = ["fuyu.tix.xin", "www.fuyu.tix.xin", "tix.xin", "www.tix.xin"];

export type WebOriginProblem = "WEB_SHARED_ORIGIN";

type PageLocation = { hostname?: string };

export function webOriginProblem(location: PageLocation | undefined): WebOriginProblem | null {
  const host = location?.hostname?.trim().toLowerCase().replace(/\.$/, "");
  if (!host) return null;
  return SHARED_SITE_HOSTS.includes(host) ? "WEB_SHARED_ORIGIN" : null;
}

export function currentWebOriginProblem(): WebOriginProblem | null {
  return webOriginProblem((globalThis as { location?: PageLocation }).location);
}
