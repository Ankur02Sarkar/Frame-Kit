import { describe, expect, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { MemoryRouter } from "react-router";
import { ReleaseNotes } from "../app/components/site/release-notes";
import { SiteFooter, SiteHeader } from "../app/components/site/site-chrome";
import noticesData from "../app/data/generated/notices.json";
import templatesData from "../app/data/generated/templates.json";
import type {
  LatestReleaseResult,
  NormalizedRelease,
  ReleasesResult,
} from "../app/lib/api";
import {
  downloadUrl,
  fetchLatestRelease,
  fetchReleases,
  primaryAsset,
} from "../app/lib/api";
import {
  alternateTargets,
  detectPlatform,
  TARGET_IDS,
} from "../app/lib/platform";
import { formatBytes, formatDate, metaFor } from "../app/lib/site";
import { ChangelogView } from "../app/views/changelog-view";
import { DocsView } from "../app/views/docs-view";
import { DownloadView } from "../app/views/download-view";
import { HomeView } from "../app/views/home-view";
import { LicensesView } from "../app/views/licenses-view";
import { TemplatesView } from "../app/views/templates-view";

const release: NormalizedRelease = {
  version: "0.2.0",
  tag: "v0.2.0",
  name: "Framekit 0.2.0",
  publishedAt: "2026-12-20T10:00:00Z",
  htmlUrl: "https://github.com/Ankur02Sarkar/Frame-Kit/releases/tag/v0.2.0",
  notes: "## Highlights\n- Faster exports\n- New template form",
  assets: [
    {
      name: "framekit-desktop-macos-aarch64.dmg",
      target: "macos-arm64",
      format: "dmg",
      size: 123_456_789,
      sha256: "a".repeat(64),
      downloadUrl:
        "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/framekit-desktop-macos-aarch64.dmg",
    },
    {
      name: "framekit-desktop-macos-x86_64.app.zip",
      target: "macos-x64",
      format: "app-zip",
      size: 120_000_000,
      sha256: "b".repeat(64),
      downloadUrl:
        "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/framekit-desktop-macos-x86_64.app.zip",
    },
    {
      name: "framekit-desktop-windows-x86_64.msix",
      target: "windows-x64",
      format: "msix",
      size: 130_000_000,
      sha256: null,
      downloadUrl:
        "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/framekit-desktop-windows-x86_64.msix",
    },
    {
      name: "framekit-desktop-linux-x86_64.tar.gz",
      target: "linux-x64",
      format: "tar-gz",
      size: 140_000_000,
      sha256: null,
      downloadUrl:
        "https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/framekit-desktop-linux-x86_64.tar.gz",
    },
  ],
};

function render(ui: React.ReactNode): string {
  return renderToStaticMarkup(
    <MemoryRouter initialEntries={["/"]}>{ui}</MemoryRouter>,
  );
}

function fakeFetch(status: number, body: unknown): typeof fetch {
  return (async () =>
    new Response(JSON.stringify(body), {
      status,
      headers: { "content-type": "application/json" },
    })) as unknown as typeof fetch;
}

describe("platform detection", () => {
  test("detects macOS, windows, linux and mobile", () => {
    expect(
      detectPlatform({
        userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)",
      }).target,
    ).toBe("macos-arm64");
    expect(
      detectPlatform({
        platform: "MacIntel",
        userAgentData: { platform: "macOS", architecture: "x86" },
      }).target,
    ).toBe("macos-x64");
    expect(
      detectPlatform({ userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" })
        .target,
    ).toBe("windows-x64");
    expect(
      detectPlatform({ userAgent: "Mozilla/5.0 (X11; Linux x86_64)" }).target,
    ).toBe("linux-x64");
    expect(
      detectPlatform({
        userAgent: "Mozilla/5.0 (X11; Linux aarch64)",
        userAgentData: { architecture: "arm" },
      }).target,
    ).toBe("linux-arm64");
    const iphone = detectPlatform({
      userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)",
    });
    expect(iphone.target).toBeNull();
    expect(iphone.osFamily).toBe("other");
    expect(alternateTargets("macos-arm64")).not.toContain("macos-arm64");
    expect(TARGET_IDS.length).toBe(5);
  });
});

describe("release API client", () => {
  test("parses latest release, empty and error states", async () => {
    const ok = await fetchLatestRelease(
      "https://api.example",
      fakeFetch(200, { ok: true, schemaVersion: 1, release }),
    );
    expect(ok.state).toBe("ok");
    if (ok.state === "ok") expect(ok.release.version).toBe("0.2.0");

    const empty = await fetchLatestRelease(
      "https://api.example",
      fakeFetch(404, {
        ok: false,
        error: { code: "no_release", message: "No public release" },
      }),
    );
    expect(empty.state).toBe("empty");

    const failed = await fetchLatestRelease(
      "https://api.example",
      fakeFetch(503, {
        ok: false,
        error: {
          code: "upstream_error",
          message: "Release service unavailable",
        },
      }),
    );
    expect(failed.state).toBe("error");
    if (failed.state === "error")
      expect(failed.message).toContain("unavailable");

    const network = await fetchLatestRelease(
      "https://api.example",
      (async () => {
        throw new Error("offline");
      }) as unknown as typeof fetch,
    );
    expect(network.state).toBe("error");
  });

  test("parses release list and sends limit", async () => {
    let requested = "";
    const fetchImpl = (async (input: RequestInfo | URL) => {
      requested = String(input);
      return new Response(
        JSON.stringify({ ok: true, schemaVersion: 1, releases: [release] }),
        {
          status: 200,
        },
      );
    }) as unknown as typeof fetch;
    const result = await fetchReleases("https://api.example/", 5, fetchImpl);
    expect(requested).toBe("https://api.example/api/releases?limit=5");
    expect(result.state).toBe("ok");

    const empty = await fetchReleases(
      "https://api.example",
      5,
      fakeFetch(200, { releases: [] }),
    );
    expect(empty.state).toBe("empty");
  });

  test("builds download urls and selects primary assets", () => {
    expect(downloadUrl("https://api.example/", "linux-x64")).toBe(
      "https://api.example/api/download/linux-x64",
    );
    expect(primaryAsset(release, "macos-arm64")?.format).toBe("dmg");
    expect(primaryAsset(release, "linux-arm64")).toBeNull();
    expect(formatBytes(1024 * 1024)).toBe("1.00 MB");
    expect(formatDate("2026-12-20T10:00:00Z")).toContain("2026");
  });
});

describe("website content and states", () => {
  test("T10-web-routes-content home has product copy, real screenshots and templates", () => {
    const html = render(<HomeView />);
    expect(html).toContain("Make videos with your coding agent");
    expect(html).toContain("Preview, edit and export on your desktop");
    expect(html).toContain("live-preview.png");
    expect(html).toContain("agent-dock.png");
    expect(html).toContain("template-detail.png");
    expect(html).toContain("timeline.png");
    expect(html).toContain("voices.png");
    expect(html).not.toContain("skills.png");
    expect(html).toContain("Launch Promo");
    expect(html).toContain("OpenCode");
    expect(html).toContain("Kokoro");
    expect(html).toContain("/download");
    expect(html).toContain("/docs");
    expect(html).not.toContain("React Router, Tailwind CSS, and Hono");
  });

  test("download page renders real release, empty and error states with no fake links", () => {
    const base = detectPlatform({
      userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)",
    });
    const okResult: LatestReleaseResult = { state: "ok", release };
    const ok = render(
      <DownloadView
        apiOrigin="https://api.example"
        result={okResult}
        initialPlatform={base}
      />,
    );
    expect(ok).toContain("Download Framekit");
    expect(ok).toContain("Framekit 0.2.0");
    expect(ok).toContain("/api/download/macos-arm64");
    expect(ok).toContain("118 MB");
    expect(ok).toContain("aaaaaaaaaaaa…");
    expect(ok).toContain("Choose another platform");
    expect(ok).toContain("Windows — x64");
    expect(ok).toContain("GitHub release");

    const empty = render(
      <DownloadView
        apiOrigin="https://api.example"
        result={{ state: "empty" }}
        initialPlatform={base}
      />,
    );
    expect(empty).toContain("No public release yet");
    expect(empty).toContain("/docs#build-from-source");
    expect(empty).toContain("Watch GitHub releases");
    expect(empty).not.toContain("/api/download/macos-arm64");

    const error = render(
      <DownloadView
        apiOrigin="https://api.example"
        result={{ state: "error", message: "Release service returned 503." }}
        initialPlatform={base}
      />,
    );
    expect(error).toContain("couldn’t load the latest release");
    expect(error).toContain("Retry");
    expect(error).toContain("GitHub releases");

    const windows = detectPlatform({
      userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)",
    });
    const winHtml = render(
      <DownloadView
        apiOrigin="https://api.example"
        result={okResult}
        initialPlatform={windows}
      />,
    );
    expect(winHtml).toContain("/api/download/windows-x64");
  });

  test("docs page renders every section and supported harness guidance", () => {
    const html = render(<DocsView />);
    for (const section of [
      "How Framekit works",
      "Connect your coding agent",
      "Video engine",
      "Make a video with your agent",
      "Templates",
      "Timeline and editing",
      "Music and audio",
      "Voiceovers",
      "Live preview",
      "Export",
      "Settings, updates and diagnostics",
      "Troubleshooting",
      "Privacy and local-first",
      "Build from source",
    ]) {
      expect(html).toContain(section);
    }
    expect(html).toContain("OpenCode");
    expect(html).toContain("Claude Code");
    expect(html).toContain("Antigravity");
    expect(html).toContain("Codex");
    expect(html).toContain("Custom skills");
    expect(html).toContain("coming in a future update");
    expect(html).toContain("Settings → Diagnostics");
    expect(html).toContain('id="build-from-source"');
    expect(html).not.toContain("framekit skill list");
  });

  test("templates page showcases all four real templates", () => {
    const html = render(<TemplatesView templates={templatesData.templates} />);
    for (const name of [
      "Launch Promo",
      "Social Reel",
      "Kinetic Title",
      "List Explainer",
    ]) {
      expect(html).toContain(name);
    }
    expect(html).toContain("/media/templates/launch-promo/preview.mp4");
    expect(html).toContain("/media/templates/launch-promo/cover.png");
    expect(html).toContain("Fill in a form");
  });

  test("changelog renders release notes safely and handles empty/error states", () => {
    const okResult: ReleasesResult = { state: "ok", releases: [release] };
    const ok = render(
      <ChangelogView apiOrigin="https://api.example" result={okResult} />,
    );
    expect(ok).toContain("Framekit 0.2.0");
    expect(ok).toContain("Faster exports");
    expect(ok).toContain("framekit-desktop-macos-aarch64.dmg");
    const injection = render(
      <ReleaseNotes
        notes={
          "<script>alert(1)</script>\n\n**Bold** and `code` and [link](https://example.com)"
        }
      />,
    );
    expect(injection).not.toContain("<script>alert(1)</script>");
    expect(injection).toContain("&lt;script&gt;alert(1)&lt;/script&gt;");
    expect(injection).toContain("<strong>Bold</strong>");
    expect(injection).toContain("<code>code</code>");
    expect(injection).toContain("https://example.com");

    const empty = render(
      <ChangelogView
        apiOrigin="https://api.example"
        result={{ state: "empty" }}
      />,
    );
    expect(empty).toContain("No releases yet");
    const error = render(
      <ChangelogView
        apiOrigin="https://api.example"
        result={{ state: "error", message: "Release service returned 503." }}
      />,
    );
    expect(error).toContain("Couldn’t load the changelog");
  });

  test("licenses page lists bundled artifacts, runtime packages and Rust crates", () => {
    const html = render(<LicensesView notices={noticesData} />);
    expect(html).toContain("Third-party licenses");
    expect(html).toContain("Framekit applications and bundled artifacts");
    expect(html).toContain("Bundled runtime packages");
    expect(html).toContain("Rust crates");
    expect(html).toContain("HyperFrames");
    expect(html).toContain("Apache-2.0");
    expect(html).toContain("Kokoro-82M");
  });

  test("public website copy has no engine names, phase language or hype", () => {
    const banned = [
      /hyperframes?/i,
      /\bphase\s+\d+[a-z]?\b/i,
      /\bnext\s+phases?\b/i,
      /\b(?:arrives?|arriving|coming)\s+in\s+phase\b/i,
      /\brevolutionary\b/i,
      /\bseamless(?:ly)?\b/i,
      /\beffortless(?:ly)?\b/i,
      /\bunleash\b/i,
      /\bsupercharge\b/i,
      /\bcutting[- ]edge\b/i,
      /\bgame[- ]chang(?:er|ing)\b/i,
      /\bworld[- ]class\b/i,
      /\bAI[- ]powered\b/i,
      /makes it real/i,
      /bring the agent/i,
      /ready when you are/i,
      /no mockups/i,
    ];
    const check = (label: string, html: string) => {
      for (const pattern of banned) {
        expect(html, `${label} matched ${pattern}`).not.toMatch(pattern);
      }
    };
    check("home", render(<HomeView />));
    check("docs", render(<DocsView />));
    check(
      "templates",
      render(<TemplatesView templates={templatesData.templates} />),
    );
    const base = detectPlatform({
      userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)",
    });
    check(
      "download",
      render(
        <DownloadView
          apiOrigin="https://api.example"
          result={{ state: "ok", release }}
          initialPlatform={base}
        />,
      ),
    );
    check(
      "download-empty",
      render(
        <DownloadView
          apiOrigin="https://api.example"
          result={{ state: "empty" }}
          initialPlatform={base}
        />,
      ),
    );
    check(
      "download-error",
      render(
        <DownloadView
          apiOrigin="https://api.example"
          result={{ state: "error", message: "Unavailable" }}
          initialPlatform={base}
        />,
      ),
    );
    check(
      "changelog",
      render(
        <ChangelogView
          apiOrigin="https://api.example"
          result={{ state: "ok", releases: [release] }}
        />,
      ),
    );
    check(
      "changelog-empty",
      render(
        <ChangelogView
          apiOrigin="https://api.example"
          result={{ state: "empty" }}
        />,
      ),
    );
    check("header", render(<SiteHeader />));
    check("footer", render(<SiteFooter />));
  });

  test("metadata includes canonical, OpenGraph and Twitter tags", () => {
    const tags = metaFor({
      title: "Download",
      description: "Get Framekit",
      path: "/download",
    });
    expect(
      tags.some((tag) => "title" in tag && tag.title === "Download — Framekit"),
    ).toBe(true);
    expect(
      tags.some((tag) => "property" in tag && tag.property === "og:url"),
    ).toBe(true);
    expect(
      tags.some((tag) => "name" in tag && tag.name === "twitter:card"),
    ).toBe(true);
  });
});
