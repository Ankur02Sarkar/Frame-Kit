import { describe, expect, test } from "bun:test";
import type { CacheLike } from "../src/cache.ts";
import { createApp } from "../src/index.ts";
import { detectTarget, normalizeRelease } from "../src/release.ts";

const REPO = "Ankur02Sarkar/Frame-Kit";

class MemoryCache implements CacheLike {
  store = new Map<string, { body: string; headers: Record<string, string> }>();
  async match(request: Request): Promise<Response | undefined> {
    const hit = this.store.get(request.url);
    if (!hit) return undefined;
    return new Response(hit.body, { headers: hit.headers });
  }
  async put(request: Request, response: Response): Promise<void> {
    const body = await response.clone().text();
    const headers: Record<string, string> = {};
    response.headers.forEach((value, key) => {
      headers[key] = value;
    });
    this.store.set(request.url, { body, headers });
  }
}

function releaseFixture(overrides: Record<string, unknown> = {}) {
  return {
    tag_name: "v0.2.0",
    name: "Framekit 0.2.0",
    draft: false,
    prerelease: false,
    html_url: "https://github.com/Ankur02Sarkar/Frame-Kit/releases/tag/v0.2.0",
    body: "## Highlights\n- Faster exports",
    published_at: "2026-12-20T10:00:00Z",
    created_at: "2026-12-20T09:00:00Z",
    assets: [
      {
        name: "framekit-desktop-macos-aarch64.dmg",
        size: 123456,
        browser_download_url:
          "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/framekit-desktop-macos-aarch64.dmg",
      },
      {
        name: "framekit-desktop-macos-x86_64.app.zip",
        size: 120000,
        browser_download_url:
          "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/framekit-desktop-macos-x86_64.app.zip",
      },
      {
        name: "framekit-desktop-windows-x86_64.msix",
        size: 130000,
        browser_download_url:
          "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/framekit-desktop-windows-x86_64.msix",
      },
      {
        name: "framekit-desktop-linux-x86_64.tar.gz",
        size: 140000,
        browser_download_url:
          "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/framekit-desktop-linux-x86_64.tar.gz",
      },
      {
        name: "framekit-desktop_0.2.0_amd64.deb",
        size: 141000,
        browser_download_url:
          "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/framekit-desktop_0.2.0_amd64.deb",
      },
      {
        name: "release-manifest.json",
        size: 500,
        browser_download_url:
          "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/release-manifest.json",
      },
      {
        name: "framekit-desktop-macos-aarch64.dmg.sha256",
        size: 100,
        browser_download_url:
          "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/framekit-desktop-macos-aarch64.dmg.sha256",
      },
    ],
    ...overrides,
  };
}

const manifestFixture = {
  artifacts: [
    {
      name: "framekit-desktop-macos-aarch64.dmg",
      sha256: "a".repeat(64),
    },
    {
      name: "framekit-desktop-windows-x86_64.msix",
      sha256: "b".repeat(64),
    },
  ],
};

function fakeFetch(
  handler: (url: string, init?: RequestInit) => Response | Promise<Response>,
): typeof fetch {
  return (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url =
      typeof input === "string"
        ? input
        : input instanceof URL
          ? input.toString()
          : input.url;
    return handler(url, init);
  }) as typeof fetch;
}

function apiFetch(
  releases: unknown[],
  options: {
    manifest?: unknown;
    status?: number;
    headers?: Record<string, string>;
  } = {},
) {
  return fakeFetch((url) => {
    if (url.includes("/repos/")) {
      if (options.status && options.status !== 200) {
        return new Response(JSON.stringify({ message: "error" }), {
          status: options.status,
          headers: options.headers ?? {},
        });
      }
      return new Response(JSON.stringify(releases), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }
    if (url.endsWith("release-manifest.json")) {
      if (options.manifest === undefined)
        return new Response("not found", { status: 404 });
      return new Response(JSON.stringify(options.manifest), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }
    return new Response("not found", { status: 404 });
  });
}

describe("release normalization", () => {
  test("T10-api-release-normalize maps Rune asset names and filters sidecars", () => {
    const release = normalizeRelease(releaseFixture() as never);
    expect(release).not.toBeNull();
    expect(release?.version).toBe("0.2.0");
    expect(
      release?.assets.map((asset) => `${asset.target}:${asset.format}`),
    ).toEqual([
      "linux-x64:tar-gz",
      "linux-x64:deb",
      "macos-arm64:dmg",
      "macos-x64:app-zip",
      "windows-x64:msix",
    ]);
    const mac = release?.assets.find((asset) => asset.target === "macos-x64");
    expect(mac?.format).toBe("app-zip");
    expect(
      release?.assets.some((asset) => asset.name.endsWith(".sha256")),
    ).toBe(false);
    expect(
      release?.assets.some((asset) => asset.name === "release-manifest.json"),
    ).toBe(false);
  });

  test("detectTarget handles Debian arch suffixes and rejects unknown/unsupported", () => {
    expect(detectTarget("framekit-desktop_0.1.0_amd64.deb", "deb")).toBe(
      "linux-x64",
    );
    expect(detectTarget("framekit-desktop_0.1.0_arm64.deb", "deb")).toBe(
      "linux-arm64",
    );
    expect(
      detectTarget("framekit-desktop-linux-aarch64.tar.gz", "tar-gz"),
    ).toBe("linux-arm64");
    expect(
      detectTarget("framekit-desktop-windows-arm64.zip", "zip"),
    ).toBeNull();
    expect(
      detectTarget("framekit-desktop-macos-universal.dmg", "dmg"),
    ).toBeNull();
    expect(detectTarget("notes.txt", null)).toBeNull();
  });

  test("draft, prerelease and incomplete releases are filtered", () => {
    expect(
      normalizeRelease(releaseFixture({ draft: true }) as never),
    ).toBeNull();
    expect(
      normalizeRelease(releaseFixture({ prerelease: true }) as never),
    ).toBeNull();
    expect(
      normalizeRelease(releaseFixture({ tag_name: "" }) as never),
    ).toBeNull();
    const missingAssets = normalizeRelease(
      releaseFixture({
        assets: [{ name: "framekit-desktop-macos-x86_64.dmg" }],
      }) as never,
    );
    expect(missingAssets?.assets).toEqual([]);
  });
});

describe("release API", () => {
  test("T10-api-release-normalize latest enriches checksums from manifest and filters old releases", async () => {
    const cache = new MemoryCache();
    const releases = [
      releaseFixture({
        tag_name: "v0.3.0-rc.1",
        prerelease: true,
        published_at: "2026-12-22T00:00:00Z",
      }),
      releaseFixture({
        tag_name: "v0.4.0",
        draft: true,
        published_at: "2026-12-23T00:00:00Z",
      }),
      releaseFixture(),
    ];
    const app = createApp({
      fetch: apiFetch(releases, { manifest: manifestFixture }),
      cache,
      now: () => Date.parse("2026-12-27T00:00:00Z"),
      repo: REPO,
    });
    const response = await app.request(
      "https://api.example/api/releases/latest",
    );
    expect(response.status).toBe(200);
    const body = await response.json();
    expect(body.ok).toBe(true);
    expect(body.release.tag).toBe("v0.2.0");
    expect(body.release.assets.length).toBe(5);
    expect(
      body.release.assets.find(
        (asset: { target: string }) => asset.target === "macos-arm64",
      ).sha256,
    ).toBe("a".repeat(64));
    expect(
      body.release.assets.find(
        (asset: { target: string }) => asset.target === "windows-x64",
      ).sha256,
    ).toBe("b".repeat(64));
    expect(
      body.release.assets.find(
        (asset: { target: string }) => asset.target === "linux-x64",
      ).sha256,
    ).toBeNull();
    expect(response.headers.get("etag")).toMatch(/^"fk-/);
    expect(response.headers.get("x-framekit-cache")).toBe("miss");
  });

  test("list validates limit and returns filtered releases in newest-first order", async () => {
    const releases = [
      releaseFixture({
        tag_name: "v0.2.0",
        published_at: "2026-12-20T10:00:00Z",
      }),
      releaseFixture({
        tag_name: "v0.1.0",
        published_at: "2026-12-10T10:00:00Z",
      }),
      releaseFixture({
        tag_name: "v0.3.0",
        prerelease: true,
        published_at: "2026-12-25T10:00:00Z",
      }),
    ];
    const app = createApp({
      fetch: apiFetch(releases),
      cache: new MemoryCache(),
      repo: REPO,
    });
    const bad = await app.request("https://api.example/api/releases?limit=0");
    expect(bad.status).toBe(400);
    expect((await bad.json()).error.code).toBe("invalid_limit");
    const badText = await app.request(
      "https://api.example/api/releases?limit=abc",
    );
    expect(badText.status).toBe(400);
    const ok = await app.request("https://api.example/api/releases?limit=1");
    expect(ok.status).toBe(200);
    const body = await ok.json();
    expect(body.releases.length).toBe(1);
    expect(body.releases[0].tag).toBe("v0.2.0");
  });

  test("no releases returns no_release JSON", async () => {
    const app = createApp({
      fetch: apiFetch([]),
      cache: new MemoryCache(),
      repo: REPO,
    });
    const response = await app.request(
      "https://api.example/api/releases/latest",
    );
    expect(response.status).toBe(404);
    expect((await response.json()).error.code).toBe("no_release");
  });

  test("T10-api-cache-errors caches 15 minutes, supports 304 ETag, and serves stale on upstream failure", async () => {
    let now = Date.parse("2026-12-27T00:00:00Z");
    let calls = 0;
    let failUpstream = false;
    const fetchImpl = fakeFetch((url) => {
      if (url.includes("/repos/")) {
        calls += 1;
        if (failUpstream) {
          return new Response("rate limited", {
            status: 403,
            headers: { "retry-after": "120", "x-ratelimit-remaining": "0" },
          });
        }
        return new Response(JSON.stringify([releaseFixture()]), {
          status: 200,
        });
      }
      return new Response("not found", { status: 404 });
    });
    const cache = new MemoryCache();
    const app = createApp({
      fetch: fetchImpl,
      cache,
      now: () => now,
      repo: REPO,
    });
    const first = await app.request("https://api.example/api/releases/latest");
    expect(first.status).toBe(200);
    const etag = first.headers.get("etag") ?? "";
    expect(calls).toBe(1);
    expect(first.headers.get("x-framekit-cache")).toBe("miss");

    now += 5 * 60 * 1000;
    const second = await app.request("https://api.example/api/releases/latest");
    expect(second.status).toBe(200);
    expect(second.headers.get("x-framekit-cache")).toBe("hit");
    expect(calls).toBe(1);
    const notModified = await app.request(
      "https://api.example/api/releases/latest",
      {
        headers: { "if-none-match": etag },
      },
    );
    expect(notModified.status).toBe(304);
    expect(notModified.headers.get("etag")).toBe(etag);

    now += 11 * 60 * 1000; // stale (>15m)
    failUpstream = true;
    const stale = await app.request("https://api.example/api/releases/latest");
    expect(stale.status).toBe(200);
    expect(stale.headers.get("x-framekit-cache")).toBe("stale");
    expect(stale.headers.get("warning")).toContain("110");
    expect(calls).toBe(2);

    // No stale entry at all: 503 with Retry-After, never leaking the upstream body/token.
    const empty = createApp({
      fetch: fetchImpl,
      cache: new MemoryCache(),
      now: () => now,
      repo: REPO,
      token: "secret-token",
    });
    const failed = await empty.request(
      "https://api.example/api/releases/latest",
    );
    expect(failed.status).toBe(503);
    const failedBody = await failed.json();
    expect(failedBody.error.code).toBe("rate_limited");
    expect(failedBody.error.retryAfter).toBe(120);
    expect(failed.headers.get("retry-after")).toBe("120");
    expect(JSON.stringify(failedBody)).not.toContain("secret-token");
  });

  test("upstream 500 and network errors map to 503; 404 maps to no_release", async () => {
    const errorApp = createApp({
      fetch: apiFetch([], { status: 500 }),
      cache: new MemoryCache(),
      repo: REPO,
    });
    const errorResponse = await errorApp.request(
      "https://api.example/api/releases/latest",
    );
    expect(errorResponse.status).toBe(503);
    expect((await errorResponse.json()).error.code).toBe("upstream_error");

    const networkApp = createApp({
      fetch: fakeFetch(() => {
        throw new Error("network down");
      }),
      cache: new MemoryCache(),
      repo: REPO,
    });
    const networkResponse = await networkApp.request(
      "https://api.example/api/releases/latest",
    );
    expect(networkResponse.status).toBe(503);

    const missingRepo = createApp({
      fetch: apiFetch([], { status: 404 }),
      cache: new MemoryCache(),
      repo: REPO,
    });
    const missingResponse = await missingRepo.request(
      "https://api.example/api/releases/latest",
    );
    expect(missingResponse.status).toBe(404);
    expect((await missingResponse.json()).error.code).toBe("no_release");
  });

  test("T10-api-download-redirect redirects valid targets and validates paths/methods", async () => {
    const app = createApp({
      fetch: apiFetch([releaseFixture()]),
      cache: new MemoryCache(),
      repo: REPO,
    });
    const ok = await app.request(
      "https://api.example/api/download/macos-arm64",
    );
    expect(ok.status).toBe(302);
    expect(ok.headers.get("location")).toBe(
      "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/framekit-desktop-macos-aarch64.dmg",
    );
    const deb = await app.request("https://api.example/api/download/linux-x64");
    expect(deb.status).toBe(302);
    expect(deb.headers.get("location")).toContain(
      "framekit-desktop-linux-x86_64.tar.gz",
    );

    const unknown = await app.request(
      "https://api.example/api/download/beos-x64",
    );
    expect(unknown.status).toBe(404);
    const unknownBody = await unknown.json();
    expect(unknownBody.error.code).toBe("unsupported_target");
    expect(unknownBody.error.supported).toContain("macos-arm64");

    const noAsset = await app.request(
      "https://api.example/api/download/linux-arm64",
    );
    expect(noAsset.status).toBe(404);
    expect((await noAsset.json()).error.code).toBe("asset_not_found");

    const post = await app.request("https://api.example/api/releases/latest", {
      method: "POST",
    });
    expect(post.status).toBe(405);
    expect((await post.json()).error.code).toBe("method_not_allowed");
    const unknownPath = await app.request("https://api.example/api/nope");
    expect(unknownPath.status).toBe(404);
    expect((await unknownPath.json()).error.code).toBe("not_found");
  });

  test("health keeps the existing contract", async () => {
    const app = createApp({
      fetch: apiFetch([]),
      cache: new MemoryCache(),
      repo: REPO,
    });
    const response = await app.request("https://api.example/api/health");
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({
      status: "ok",
      service: "framekit-api",
    });
  });
});
