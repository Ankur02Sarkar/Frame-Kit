import { Hono } from "hono";
import {
  type CacheLike,
  etagFor,
  FRESH_TTL_MS,
  readCache,
  STALE_TTL_MS,
  writeCache,
} from "./cache.ts";
import {
  fetchGitHubReleases,
  fetchManifestJson,
  GitHubFetchError,
} from "./github.ts";
import {
  type GitHubRelease,
  normalizeRelease,
  parseManifestChecksums,
} from "./release.ts";
import {
  type ApiErrorBody,
  type NormalizedRelease,
  SUPPORTED_TARGETS,
} from "./types.ts";

export const DEFAULT_GITHUB_REPO = "Ankur02Sarkar/Frame-Kit";
export const DEFAULT_API_ORIGIN = "http://127.0.0.1:8787";
const RELEASE_CACHE_SCHEMA = 1;
const EXTERNAL_CACHE_CONTROL =
  "public, max-age=300, stale-while-revalidate=600";

export interface AppDependencies {
  fetch?: typeof fetch;
  cache?: CacheLike | null;
  now?: () => number;
  repo?: string;
  token?: string | null;
}

interface ReleaseCachePayload {
  schemaVersion: number;
  releases: NormalizedRelease[];
}

type AppEnv = { Bindings: Env };

interface ResolvedDeps {
  fetchImpl: typeof fetch;
  cache: CacheLike | null;
  now: () => number;
  repo: string;
  token: string | null;
}

class ApiHttpError extends Error {
  status: number;
  body: ApiErrorBody;
  headers: Record<string, string>;
  constructor(
    status: number,
    body: ApiErrorBody,
    headers: Record<string, string> = {},
  ) {
    super(body.error.message);
    this.status = status;
    this.body = body;
    this.headers = headers;
  }
}

function defaultCache(): CacheLike | null {
  if (typeof caches !== "undefined" && caches.default) {
    return caches.default as unknown as CacheLike;
  }
  return null;
}

function resolveDeps(c: { env?: Env }, deps: AppDependencies): ResolvedDeps {
  const env = c.env;
  const fetchImpl = deps.fetch ?? globalThis.fetch.bind(globalThis);
  return {
    fetchImpl,
    cache: deps.cache !== undefined ? deps.cache : defaultCache(),
    now: deps.now ?? Date.now,
    repo:
      (deps.repo ?? env?.GITHUB_REPO ?? DEFAULT_GITHUB_REPO).trim() ||
      DEFAULT_GITHUB_REPO,
    token: deps.token ?? (env?.GITHUB_TOKEN ? String(env.GITHUB_TOKEN) : null),
  };
}

function errorBody(
  code: string,
  message: string,
  extra: Partial<ApiErrorBody["error"]> = {},
): ApiErrorBody {
  return { ok: false, error: { code, message, ...extra } };
}

function noReleaseError(): ApiHttpError {
  return new ApiHttpError(
    404,
    errorBody("no_release", "No public release is available yet.", {
      hint: "Watch the GitHub releases page or build from source.",
    }),
  );
}

async function loadReleases(
  deps: ResolvedDeps,
  limit: number,
): Promise<{
  releases: NormalizedRelease[];
  cacheState: "hit" | "miss" | "stale";
}> {
  const cacheKey = `releases:v${RELEASE_CACHE_SCHEMA}:${deps.repo}:${limit}`;
  const cached = await readCache<ReleaseCachePayload>(deps.cache, cacheKey);
  const now = deps.now();
  if (
    cached &&
    cached.data.schemaVersion === RELEASE_CACHE_SCHEMA &&
    now - cached.storedAt < FRESH_TTL_MS
  ) {
    return {
      releases: cached.data.releases.slice(0, limit),
      cacheState: "hit",
    };
  }

  try {
    const perPage = Math.max(limit, 20);
    const raw = await fetchGitHubReleases(deps.repo, perPage, {
      fetchImpl: deps.fetchImpl,
      token: deps.token,
      now: deps.now,
    });
    const candidates = raw
      .filter(
        (release) => release.draft !== true && release.prerelease !== true,
      )
      .sort((a, b) => releaseTimestamp(b).localeCompare(releaseTimestamp(a)))
      .slice(0, limit);
    const normalized = await Promise.all(
      candidates.map(async (release) => normalizeWithManifest(release, deps)),
    );
    const releases = normalized.filter(
      (item): item is NormalizedRelease => item !== null,
    );
    if (releases.length > 0) {
      await writeCache(deps.cache, cacheKey, {
        storedAt: now,
        data: { schemaVersion: RELEASE_CACHE_SCHEMA, releases },
      });
    }
    return { releases, cacheState: "miss" };
  } catch (error) {
    if (error instanceof GitHubFetchError && error.status === 404) {
      throw noReleaseError();
    }
    const stale =
      cached &&
      cached.data.schemaVersion === RELEASE_CACHE_SCHEMA &&
      now - cached.storedAt < STALE_TTL_MS
        ? cached.data.releases.slice(0, limit)
        : null;
    if (stale && stale.length > 0) {
      return { releases: stale, cacheState: "stale" };
    }
    if (error instanceof GitHubFetchError) {
      const retryAfter =
        error.retryAfter ?? (error.rateLimited ? 60 : undefined);
      throw new ApiHttpError(
        503,
        errorBody(
          error.rateLimited ? "rate_limited" : "upstream_error",
          error.rateLimited
            ? "The release service is rate limited right now."
            : "Could not reach the release service.",
          {
            hint: "Try again shortly or open the GitHub releases page.",
            retryAfter,
          },
        ),
        retryAfter ? { "Retry-After": String(retryAfter) } : {},
      );
    }
    throw new ApiHttpError(
      503,
      errorBody("upstream_error", "Could not reach the release service.", {
        hint: "Try again shortly or open the GitHub releases page.",
      }),
    );
  }
}

function releaseTimestamp(release: GitHubRelease): string {
  if (typeof release.published_at === "string") return release.published_at;
  if (typeof release.created_at === "string") return release.created_at;
  return "";
}

async function normalizeWithManifest(
  release: GitHubRelease,
  deps: ResolvedDeps,
): Promise<NormalizedRelease | null> {
  const assets = Array.isArray(release.assets)
    ? (release.assets as Array<Record<string, unknown>>)
    : [];
  const manifestAsset = assets.find(
    (asset) => asset.name === "release-manifest.json",
  );
  const manifestUrl =
    manifestAsset && typeof manifestAsset.browser_download_url === "string"
      ? manifestAsset.browser_download_url
      : null;
  let manifestSha: Map<string, string> | undefined;
  if (manifestUrl?.startsWith("https://")) {
    const payload = await fetchManifestJson(manifestUrl, {
      fetchImpl: deps.fetchImpl,
      token: deps.token,
      now: deps.now,
    });
    if (payload) manifestSha = parseManifestChecksums(payload);
  }
  return normalizeRelease(release, manifestSha);
}

function withHeaders(
  headers: Record<string, string>,
  cacheState: "hit" | "miss" | "stale",
): Record<string, string> {
  const out: Record<string, string> = {
    ...headers,
    "Cache-Control": EXTERNAL_CACHE_CONTROL,
    "X-Framekit-Cache": cacheState,
  };
  if (cacheState === "stale") out.Warning = '110 - "Response is stale"';
  return out;
}

function jsonResponse(
  request: Request,
  payload: unknown,
  extraHeaders: Record<string, string> = {},
): Response {
  const text = JSON.stringify(payload);
  const etag = etagFor(text);
  const headers: Record<string, string> = {
    "Content-Type": "application/json; charset=utf-8",
    ETag: etag,
    ...extraHeaders,
  };
  if (request.headers.get("if-none-match") === etag) {
    return new Response(null, { status: 304, headers });
  }
  return new Response(text, { status: 200, headers });
}

function errorResponse(error: unknown): Response {
  if (error instanceof ApiHttpError) {
    return new Response(JSON.stringify(error.body), {
      status: error.status,
      headers: {
        "Content-Type": "application/json; charset=utf-8",
        ...error.headers,
      },
    });
  }
  return new Response(
    JSON.stringify(
      errorBody("internal_error", "Unexpected release API error."),
    ),
    {
      status: 500,
      headers: { "Content-Type": "application/json; charset=utf-8" },
    },
  );
}

function parseLimit(raw: string | undefined): number | null {
  if (raw === undefined || raw === "") return 10;
  if (!/^\d+$/.test(raw)) return null;
  const value = Number(raw);
  if (!Number.isInteger(value) || value < 1 || value > 20) return null;
  return value;
}

function methodNotAllowed(): Response {
  return new Response(
    JSON.stringify(
      errorBody("method_not_allowed", "Use GET for this endpoint."),
    ),
    {
      status: 405,
      headers: {
        "Content-Type": "application/json; charset=utf-8",
        Allow: "GET",
      },
    },
  );
}

export function createApp(deps: AppDependencies = {}): Hono<AppEnv> {
  const app = new Hono<AppEnv>();

  app.get("/", (c) =>
    c.json({
      service: "framekit-api",
      status: "ok",
      endpoints: [
        "/api/health",
        "/api/releases/latest",
        "/api/releases?limit=10",
        "/api/download/:target",
      ],
    }),
  );

  app.get("/api/health", (c) =>
    c.json({ status: "ok", service: "framekit-api" }),
  );

  app.get("/api/releases/latest", async (c) => {
    try {
      const resolved = resolveDeps(c, deps);
      const { releases, cacheState } = await loadReleases(resolved, 1);
      const release = releases[0];
      if (!release) throw noReleaseError();
      return jsonResponse(
        c.req.raw,
        { ok: true, schemaVersion: 1, release },
        withHeaders({}, cacheState),
      );
    } catch (error) {
      return errorResponse(error);
    }
  });

  app.get("/api/releases", async (c) => {
    const limit = parseLimit(c.req.query("limit"));
    if (limit === null) {
      return c.json(
        errorBody(
          "invalid_limit",
          "limit must be an integer between 1 and 20.",
          {
            hint: "Example: /api/releases?limit=5",
          },
        ),
        400,
      );
    }
    try {
      const resolved = resolveDeps(c, deps);
      const { releases, cacheState } = await loadReleases(resolved, limit);
      return jsonResponse(
        c.req.raw,
        { ok: true, schemaVersion: 1, releases },
        withHeaders({}, cacheState),
      );
    } catch (error) {
      return errorResponse(error);
    }
  });

  app.get("/api/download/:target", async (c) => {
    const target = c.req.param("target");
    if (!(SUPPORTED_TARGETS as readonly string[]).includes(target)) {
      return c.json(
        errorBody("unsupported_target", `Unknown download target: ${target}`, {
          supported: SUPPORTED_TARGETS,
          hint: `Use one of: ${SUPPORTED_TARGETS.join(", ")}`,
        }),
        404,
      );
    }
    try {
      const resolved = resolveDeps(c, deps);
      const { releases } = await loadReleases(resolved, 1);
      const release = releases[0];
      if (!release) throw noReleaseError();
      const asset = release.assets.find((item) => item.target === target);
      if (!asset) {
        return c.json(
          errorBody(
            "asset_not_found",
            `Release ${release.tag} has no ${target} download.`,
            {
              supported: SUPPORTED_TARGETS,
              hint: "Pick another platform or open the GitHub release page.",
            },
          ),
          404,
        );
      }
      return c.redirect(asset.downloadUrl, 302);
    } catch (error) {
      return errorResponse(error);
    }
  });

  app.all("/api/health", methodNotAllowed);
  app.all("/api/releases/latest", methodNotAllowed);
  app.all("/api/releases", methodNotAllowed);
  app.all("/api/download/:target", methodNotAllowed);

  app.notFound((c) =>
    c.json(errorBody("not_found", `No API route matches ${c.req.path}.`), 404),
  );

  return app;
}

const app = createApp();

export default app;
