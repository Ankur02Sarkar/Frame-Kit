import type { GitHubRelease } from "./release.ts";

export class GitHubFetchError extends Error {
  status: number;
  rateLimited: boolean;
  retryAfter: number | null;
  constructor(
    message: string,
    status: number,
    rateLimited: boolean,
    retryAfter: number | null,
  ) {
    super(message);
    this.name = "GitHubFetchError";
    this.status = status;
    this.rateLimited = rateLimited;
    this.retryAfter = retryAfter;
  }
}

export interface FetchOptions {
  fetchImpl: typeof fetch;
  token?: string | null;
  now?: () => number;
  timeoutMs?: number;
}

const DEFAULT_TIMEOUT_MS = 9000;

function parseRetryAfter(response: Response, nowMs: number): number | null {
  const retryAfter = response.headers.get("retry-after");
  if (retryAfter) {
    const seconds = Number(retryAfter);
    if (Number.isFinite(seconds) && seconds >= 0) return Math.ceil(seconds);
    const date = Date.parse(retryAfter);
    if (Number.isFinite(date))
      return Math.max(0, Math.ceil((date - nowMs) / 1000));
  }
  const reset = response.headers.get("x-ratelimit-reset");
  if (reset) {
    const seconds = Number(reset);
    if (Number.isFinite(seconds)) {
      return Math.max(1, Math.ceil((seconds * 1000 - nowMs) / 1000));
    }
  }
  return null;
}

async function fetchWithTimeout(
  fetchImpl: typeof fetch,
  url: string,
  init: RequestInit,
  timeoutMs: number,
): Promise<Response> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    return await fetchImpl(url, { ...init, signal: controller.signal });
  } finally {
    clearTimeout(timer);
  }
}

function githubHeaders(token?: string | null): Record<string, string> {
  const headers: Record<string, string> = {
    Accept: "application/vnd.github+json",
    "User-Agent": "Framekit-Release-API",
    "X-GitHub-Api-Version": "2022-11-28",
  };
  if (token) headers.Authorization = `Bearer ${token}`;
  return headers;
}

/** Fetches recent releases for a repo. A 404 means the repo/has-no-releases. */
export async function fetchGitHubReleases(
  repo: string,
  perPage: number,
  options: FetchOptions,
): Promise<GitHubRelease[]> {
  const nowMs = (options.now ?? Date.now)();
  const url = `https://api.github.com/repos/${repo}/releases?per_page=${Math.max(1, Math.min(100, perPage))}`;
  let response: Response;
  try {
    response = await fetchWithTimeout(
      options.fetchImpl,
      url,
      { method: "GET", headers: githubHeaders(options.token) },
      options.timeoutMs ?? DEFAULT_TIMEOUT_MS,
    );
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new GitHubFetchError(`github unreachable: ${reason}`, 0, false, null);
  }
  if (response.status === 404) {
    throw new GitHubFetchError("github repo not found", 404, false, null);
  }
  if (!response.ok) {
    const rateLimited =
      response.status === 403 || response.status === 429
        ? response.headers.get("x-ratelimit-remaining") === "0" ||
          response.status === 429 ||
          Boolean(response.headers.get("retry-after"))
        : false;
    throw new GitHubFetchError(
      `github returned ${response.status}`,
      response.status,
      rateLimited,
      parseRetryAfter(response, nowMs),
    );
  }
  let payload: unknown;
  try {
    payload = await response.json();
  } catch {
    throw new GitHubFetchError(
      "github returned invalid JSON",
      502,
      false,
      null,
    );
  }
  if (!Array.isArray(payload)) return [];
  return payload as GitHubRelease[];
}

/** Fetches release-manifest.json text from an asset URL; null on any failure. */
export async function fetchManifestJson(
  url: string,
  options: FetchOptions,
): Promise<unknown | null> {
  try {
    const response = await fetchWithTimeout(
      options.fetchImpl,
      url,
      {
        method: "GET",
        headers: {
          Accept: "application/json",
          "User-Agent": "Framekit-Release-API",
        },
      },
      Math.min(options.timeoutMs ?? DEFAULT_TIMEOUT_MS, 6000),
    );
    if (!response.ok) return null;
    return await response.json();
  } catch {
    return null;
  }
}
