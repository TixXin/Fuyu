const OPEN_ROUTES: ReadonlySet<string> = new Set(["", "push"]);

function routeOf(url: string): string | null {
  const scheme = /^[a-z][a-z0-9+.-]*:\/\/([^?#]*)/i.exec(url);
  const rest = scheme ? scheme[1] : url.startsWith("/") ? url.split(/[?#]/)[0] : null;
  return rest === null ? null : rest.replace(/^\/+|\/+$/g, "").toLowerCase();
}

export function externalPath(url: string): string {
  const route = routeOf(url);
  return route !== null && OPEN_ROUTES.has(route) ? url : "/";
}
