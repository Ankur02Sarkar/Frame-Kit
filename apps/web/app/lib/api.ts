import { TARGET_IDS, type TargetId } from "./platform";

export { TARGET_IDS, type TargetId };

export interface NormalizedAsset {
  name: string;
  target: TargetId;
  format: string;
  size: number;
  sha256: string | null;
  downloadUrl: string;
}

export interface NormalizedRelease {
  version: string;
  tag: string;
  name: string;
  publishedAt: string;
  htmlUrl: string;
  notes: string;
  assets: NormalizedAsset[];
}

export type LatestReleaseResult =
  | { state: "ok"; release: NormalizedRelease }
  | { state: "empty" }
  | { state: "error"; message: string };

export type ReleasesResult =
  | { state: "ok"; releases: NormalizedRelease[] }
  | { state: "empty" }
  | { state: "error"; message: string };

interface ApiErrorShape {
  ok?: boolean;
  error?: { code?: string; message?: string; hint?: string };
}

function apiUrl(origin: string, path: string): string {
  const base = origin.trim().replace(/\/+$/, "");
  return `${base}${path}`;
}

async function getJson(
  url: string,
  fetchImpl: typeof fetch,
  timeoutMs = 8000,
): Promise<{ status: number; body: unknown }> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const response = await fetchImpl(url, {
      method: "GET",
      headers: { Accept: "application/json" },
      signal: controller.signal,
    });
    let body: unknown = null;
    try {
      body = await response.json();
    } catch {
      body = null;
    }
    return { status: response.status, body };
  } finally {
    clearTimeout(timer);
  }
}

function describeError(status: number, body: unknown): string {
  const parsed = (body ?? {}) as ApiErrorShape;
  if (parsed.error?.message) return parsed.error.message;
  if (status === 503) return "The release service is temporarily unavailable.";
  return `Release service returned ${status}.`;
}

export async function fetchLatestRelease(
  apiOrigin: string,
  fetchImpl: typeof fetch = fetch,
): Promise<LatestReleaseResult> {
  try {
    const { status, body } = await getJson(
      apiUrl(apiOrigin, "/api/releases/latest"),
      fetchImpl,
    );
    const parsed = body as ApiErrorShape & { release?: NormalizedRelease };
    if (status === 200 && parsed?.release) {
      return { state: "ok", release: parsed.release };
    }
    if (status === 404 && parsed?.error?.code === "no_release") {
      return { state: "empty" };
    }
    if (status === 404 && !parsed?.error) {
      return { state: "empty" };
    }
    return { state: "error", message: describeError(status, body) };
  } catch (error) {
    const reason =
      error instanceof Error && error.name === "AbortError"
        ? "The release service timed out."
        : "Could not reach the release service.";
    return { state: "error", message: reason };
  }
}

export async function fetchReleases(
  apiOrigin: string,
  limit = 10,
  fetchImpl: typeof fetch = fetch,
): Promise<ReleasesResult> {
  try {
    const { status, body } = await getJson(
      apiUrl(
        apiOrigin,
        `/api/releases?limit=${encodeURIComponent(String(limit))}`,
      ),
      fetchImpl,
    );
    const parsed = body as ApiErrorShape & { releases?: NormalizedRelease[] };
    if (status === 200 && Array.isArray(parsed?.releases)) {
      if (parsed.releases.length === 0) return { state: "empty" };
      return { state: "ok", releases: parsed.releases };
    }
    if (status === 404) return { state: "empty" };
    return { state: "error", message: describeError(status, body) };
  } catch (error) {
    const reason =
      error instanceof Error && error.name === "AbortError"
        ? "The release service timed out."
        : "Could not reach the release service.";
    return { state: "error", message: reason };
  }
}

export function downloadUrl(apiOrigin: string, target: TargetId): string {
  return apiUrl(apiOrigin, `/api/download/${target}`);
}

export function primaryAsset(
  release: NormalizedRelease,
  target: TargetId,
): NormalizedAsset | null {
  return release.assets.find((asset) => asset.target === target) ?? null;
}

export function assetsForTarget(
  release: NormalizedRelease,
  target: TargetId,
): NormalizedAsset[] {
  return release.assets.filter((asset) => asset.target === target);
}
