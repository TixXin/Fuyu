import type { Context, HttpFetch } from "@fuyu/plugin-base";
import { FETCH_PAGE, type IssueItem, type SortKey } from "./model.ts";

export interface RateInfo {
  remaining: number;
  limit: number;
  resetUnix: number;
}

interface RawGitHubIssue {
  number?: number;
  title?: string;
  html_url?: string;
  updated_at?: string;
  comments?: number;
  pull_request?: unknown;
  repository_url?: string;
  user?: { login?: string };
}

export interface RepoFetchAnswer {
  status: number;
  items: IssueItem[] | null;
  more: boolean;
  etag: string | null;
  rate: RateInfo | null;
  moved: boolean;
  movedTo: string | null;
  errorMessage: string | null;
}

export interface RepoInfoAnswer {
  status: number;
  fullName: string | null;
  rate: RateInfo | null;
  errorMessage: string | null;
}

const USER_AGENT = "Fuyu-GitHub-Issues";
const REQUEST_TIMEOUT_MS = 15_000;
const MAX_PAGES = 4;

const HEADERS = {
  Accept: "application/vnd.github+json",
  "X-GitHub-Api-Version": "2022-11-28",
  "User-Agent": USER_AGENT,
};

const MOVED = new Set([301, 302, 307, 308]);

function readRate(headers: Headers): RateInfo | null {
  const rem = headers.get("x-ratelimit-remaining");
  const lim = headers.get("x-ratelimit-limit");
  const rst = headers.get("x-ratelimit-reset");
  if (rem === null || lim === null || rst === null) return null;
  const remaining = Number(rem);
  const limit = Number(lim);
  const resetUnix = Number(rst);
  if (!Number.isFinite(remaining) || !Number.isFinite(limit) || !Number.isFinite(resetUnix)) return null;
  return { remaining, limit, resetUnix };
}

async function errorMessageOf(response: Response): Promise<string> {
  try {
    const body = (await response.json()) as { message?: string };
    if (typeof body?.message === "string" && body.message.trim() !== "") return body.message.trim();
  } catch {
    return `HTTP ${response.status}`;
  }
  return `HTTP ${response.status}`;
}

type HttpApi = { http?: { fetch?: HttpFetch } };

export function resolveFetcher(ctx: Context): HttpFetch {
  return (input, init) => {
    const httpFetch = (ctx as unknown as HttpApi).http?.fetch;
    return httpFetch ? httpFetch(input, init) : fetch(input, init);
  };
}

async function requestInTime(fetcher: HttpFetch, url: string, headers: Record<string, string>): Promise<Response> {
  const signal = AbortSignal.timeout(REQUEST_TIMEOUT_MS);
  const late = new Promise<never>((_resolve, reject) => {
    signal.onabort = () => reject(signal.reason);
  });
  return (await Promise.race([fetcher(url, { headers, signal }), late])) as Response;
}

async function getFollowing(fetcher: HttpFetch, url: string, headers: Record<string, string>): Promise<{ response: Response; moved: boolean }> {
  let response = await requestInTime(fetcher, url, headers);
  let moved = response.redirected;
  for (let hops = 0; hops < 3 && MOVED.has(response.status); hops += 1) {
    const location = response.headers.get("location");
    if (!location) break;
    moved = true;
    response = await requestInTime(fetcher, new URL(location, url).toString(), headers);
  }
  return { response, moved };
}

function repoPath(repo: string): string {
  const [owner, name] = repo.split("/", 2);
  return `${encodeURIComponent(owner)}/${encodeURIComponent(name)}`;
}

export function repoFromApiUrl(url: unknown): string | null {
  if (typeof url !== "string") return null;
  const match = /\/repos\/([^/]+\/[^/?#]+)$/.exec(url);
  return match ? decodeURIComponent(match[1]) : null;
}

export function issuesUrl(repo: string, sort: SortKey, labels: string, page = 1): string {
  const params = new URLSearchParams({ state: "open", sort, direction: "desc", per_page: String(FETCH_PAGE) });
  const list = labels
    .split(",")
    .map((label) => label.trim())
    .filter(Boolean);
  if (list.length > 0) params.set("labels", list.join(","));
  if (page > 1) params.set("page", String(page));
  return `https://api.github.com/repos/${repoPath(repo)}/issues?${params.toString()}`;
}

function toItem(repo: string, raw: RawGitHubIssue): IssueItem | null {
  if (typeof raw.number !== "number" || typeof raw.title !== "string") return null;
  return {
    id: `${repo}#${raw.number}`,
    number: raw.number,
    title: raw.title,
    author: typeof raw.user?.login === "string" ? raw.user.login : "",
    updatedAt: typeof raw.updated_at === "string" ? raw.updated_at : "",
    comments: typeof raw.comments === "number" ? raw.comments : 0,
    url: typeof raw.html_url === "string" ? raw.html_url : "",
    pull: raw.pull_request !== undefined && raw.pull_request !== null,
  };
}

async function readIssues(response: Response): Promise<RawGitHubIssue[]> {
  const data: unknown = await response.json();
  return Array.isArray(data) ? (data as RawGitHubIssue[]) : [];
}

function toItems(repo: string, raws: readonly RawGitHubIssue[]): IssueItem[] {
  return raws.map((raw) => toItem(repo, raw)).filter((item) => item !== null);
}

export async function fetchRepoIssues(
  fetcher: HttpFetch,
  repo: string,
  sort: SortKey,
  labels: string,
  etag: string | null,
  includePulls = true,
): Promise<RepoFetchAnswer> {
  const headers: Record<string, string> = { ...HEADERS };
  if (etag) headers["If-None-Match"] = etag;
  const { response, moved } = await getFollowing(fetcher, issuesUrl(repo, sort, labels), headers);
  let rate = readRate(response.headers);
  const base = { more: false, rate, moved, movedTo: null };

  if (response.status === 304) {
    return { ...base, status: 304, items: null, etag, errorMessage: null };
  }
  if (!response.ok) {
    return { ...base, status: response.status, items: null, etag: null, errorMessage: await errorMessageOf(response) };
  }

  const list = await readIssues(response);
  const items = toItems(repo, list);
  let last = list.length;
  for (let page = 2; !includePulls && page <= MAX_PAGES && last >= FETCH_PAGE && items.every((item) => item.pull); page += 1) {
    if (rate && rate.remaining <= 0) break;
    const next = await getFollowing(fetcher, issuesUrl(repo, sort, labels, page), { ...HEADERS });
    rate = readRate(next.response.headers) ?? rate;
    if (!next.response.ok) break;
    const raws = await readIssues(next.response);
    last = raws.length;
    items.push(...toItems(repo, raws));
  }
  const movedTo = moved ? repoFromApiUrl(list[0]?.repository_url) : null;
  return {
    ...base,
    rate,
    status: 200,
    items,
    more: last >= FETCH_PAGE,
    movedTo,
    etag: response.headers.get("etag") ?? etag,
    errorMessage: null,
  };
}

export async function fetchRepoInfo(fetcher: HttpFetch, repo: string): Promise<RepoInfoAnswer> {
  const { response } = await getFollowing(fetcher, `https://api.github.com/repos/${repoPath(repo)}`, { ...HEADERS });
  const rate = readRate(response.headers);
  if (!response.ok) {
    return { status: response.status, fullName: null, rate, errorMessage: await errorMessageOf(response) };
  }
  const body = (await response.json()) as { full_name?: unknown; private?: unknown };
  const fullName = typeof body?.full_name === "string" ? body.full_name : null;
  return { status: 200, fullName, rate, errorMessage: null };
}
