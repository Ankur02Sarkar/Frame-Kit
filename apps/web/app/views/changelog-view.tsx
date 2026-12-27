import {
  CalendarDays,
  ExternalLink,
  History,
  Package,
  RefreshCw,
  TriangleAlert,
} from "lucide-react";
import { Link } from "react-router";
import { ReleaseNotes } from "~/components/site/release-notes";
import { buttonVariants } from "~/components/ui/button";
import { assetsForTarget, type ReleasesResult } from "~/lib/api";
import { TARGET_IDS, TARGET_SPECS } from "~/lib/platform";
import { formatBytes, formatDate, GITHUB_URL, RELEASES_URL } from "~/lib/site";
import { cn } from "~/lib/utils";

interface ChangelogViewProps {
  apiOrigin: string;
  result: ReleasesResult;
}

export function ChangelogView({ result }: ChangelogViewProps) {
  return (
    <>
      <section className="hero-surface border-b border-line">
        <div className="site-container py-16 sm:py-20">
          <div className="eyebrow mb-4">
            <History className="size-3.5" aria-hidden="true" />
            Changelog
          </div>
          <h1 className="page-title max-w-3xl">What changed in Framekit.</h1>
          <p className="mt-5 max-w-2xl text-[16px] leading-relaxed text-ink-muted">
            Release notes and downloadable assets come straight from the GitHub
            releases API. Drafts and prereleases are filtered out; if the
            release service is unavailable this page shows a retry instead of
            stale or invented entries.
          </p>
          <div className="mt-7 flex flex-wrap gap-2">
            <span className="chip chip-accent">Live from /api/releases</span>
            <a
              href={RELEASES_URL}
              target="_blank"
              rel="noreferrer noopener"
              className="chip"
            >
              GitHub releases{" "}
              <ExternalLink className="size-3" aria-hidden="true" />
            </a>
          </div>
        </div>
      </section>

      <section className="site-container py-12 sm:py-16">
        {result.state === "ok" ? (
          <div className="grid gap-8 lg:grid-cols-[minmax(0,1fr)_260px]">
            <div className="grid gap-6">
              {result.releases.map((release, index) => (
                <article
                  key={release.tag}
                  id={release.tag}
                  className="panel overflow-hidden"
                >
                  <header className="flex flex-wrap items-start justify-between gap-4 border-b border-line bg-surface-raised p-6">
                    <div>
                      <div className="flex flex-wrap items-center gap-2">
                        {index === 0 ? (
                          <span className="chip chip-accent">Latest</span>
                        ) : null}
                        <span className="chip">v{release.version}</span>
                        <span className="flex items-center gap-1.5 text-xs text-ink-faint">
                          <CalendarDays
                            className="size-3.5"
                            aria-hidden="true"
                          />
                          {formatDate(release.publishedAt)}
                        </span>
                      </div>
                      <h2 className="mt-3 text-2xl font-bold tracking-[-0.025em] text-ink">
                        {release.name}
                      </h2>
                    </div>
                    <a
                      href={release.htmlUrl}
                      target="_blank"
                      rel="noreferrer noopener"
                      className="link-arrow text-sm no-underline"
                    >
                      GitHub release
                      <ExternalLink className="size-3.5" aria-hidden="true" />
                    </a>
                  </header>
                  <div className="p-6">
                    <ReleaseNotes notes={release.notes} />
                    <div className="mt-6 border-t border-line pt-5">
                      <div className="footer-heading mb-3 flex items-center gap-2">
                        <Package className="size-3.5" aria-hidden="true" />
                        Assets
                      </div>
                      {release.assets.length === 0 ? (
                        <p className="text-sm text-ink-muted">
                          No matching platform assets in this release.
                        </p>
                      ) : (
                        <ul className="grid gap-2 sm:grid-cols-2">
                          {TARGET_IDS.map((target) => {
                            const assets = assetsForTarget(release, target);
                            if (assets.length === 0) return null;
                            return (
                              <li
                                key={target}
                                className="flex items-center justify-between gap-3 rounded-lg border border-line bg-surface-raised px-3.5 py-2.5"
                              >
                                <a
                                  href={assets[0].downloadUrl}
                                  target="_blank"
                                  rel="noreferrer noopener"
                                  className="text-sm font-medium text-ink no-underline hover:text-ember"
                                >
                                  {TARGET_SPECS[target].shortLabel}
                                </a>
                                <span className="font-mono text-[10.5px] text-ink-faint">
                                  {assets
                                    .map((asset) => asset.format)
                                    .join(", ")}{" "}
                                  · {formatBytes(assets[0].size)}
                                </span>
                              </li>
                            );
                          })}
                        </ul>
                      )}
                      <div className="mt-4 flex flex-wrap gap-3 text-sm">
                        <Link
                          to="/download"
                          className="link-arrow no-underline"
                        >
                          Download latest →
                        </Link>
                        <a
                          href={release.htmlUrl}
                          target="_blank"
                          rel="noreferrer noopener"
                          className="text-ink-muted underline decoration-line underline-offset-4 hover:text-ink"
                        >
                          All files &amp; checksums on GitHub
                        </a>
                      </div>
                    </div>
                  </div>
                </article>
              ))}
              {result.releases.length === 0 ? <EmptyChangelog /> : null}
            </div>
            <aside className="hidden lg:block">
              <div className="panel sticky top-24 p-4">
                <div className="footer-heading mb-2">Releases</div>
                <ul className="grid gap-1">
                  {result.releases.map((release) => (
                    <li key={release.tag}>
                      <a
                        href={`#${release.tag}`}
                        className="flex items-center justify-between rounded-md px-2 py-1.5 text-[13px] text-ink-muted no-underline hover:bg-surface-raised hover:text-ink"
                      >
                        <span>v{release.version}</span>
                        <span className="font-mono text-[10px] text-ink-faint">
                          {formatDate(release.publishedAt)}
                        </span>
                      </a>
                    </li>
                  ))}
                </ul>
                <div className="mt-4 border-t border-line pt-3">
                  <a
                    href={GITHUB_URL}
                    target="_blank"
                    rel="noreferrer noopener"
                    className="footer-link text-[13px]"
                  >
                    Repository on GitHub
                  </a>
                </div>
              </div>
            </aside>
          </div>
        ) : result.state === "empty" ? (
          <EmptyChangelog />
        ) : (
          <div className="panel p-7 sm:p-10">
            <div className="flex items-start gap-4">
              <span className="icon-tile text-[var(--fk-color-warning)]">
                <TriangleAlert className="size-[18px]" aria-hidden="true" />
              </span>
              <div>
                <h2 className="section-title">Couldn’t load the changelog.</h2>
                <p className="mt-3 max-w-xl text-[15px] leading-relaxed text-ink-muted">
                  {result.message}
                </p>
                <div className="mt-5 flex flex-wrap gap-3">
                  <Link
                    to="/changelog"
                    reloadDocument
                    className={cn(
                      buttonVariants({ size: "lg" }),
                      "h-10 gap-2 rounded-lg px-4 text-sm font-semibold no-underline",
                    )}
                  >
                    <RefreshCw className="size-4" aria-hidden="true" />
                    Retry
                  </Link>
                  <a
                    href={RELEASES_URL}
                    target="_blank"
                    rel="noreferrer noopener"
                    className={cn(
                      buttonVariants({ variant: "outline", size: "lg" }),
                      "h-10 gap-2 rounded-lg px-4 text-sm font-semibold no-underline",
                    )}
                  >
                    GitHub releases
                    <ExternalLink className="size-4" aria-hidden="true" />
                  </a>
                </div>
              </div>
            </div>
          </div>
        )}
      </section>
    </>
  );
}

function EmptyChangelog() {
  return (
    <div className="panel p-7 sm:p-10">
      <div className="eyebrow mb-3">No releases yet</div>
      <h2 className="section-title">
        The first public release hasn’t been published.
      </h2>
      <p className="mt-4 max-w-2xl text-[15px] leading-relaxed text-ink-muted">
        Once the release workflow publishes a tagged build, its notes and assets
        appear here automatically. Until then you can build Framekit from source
        or watch the repository.
      </p>
      <div className="mt-6 flex flex-wrap gap-3">
        <Link
          to="/docs#build-from-source"
          className={cn(
            buttonVariants({ size: "lg" }),
            "h-10 rounded-lg px-4 text-sm font-semibold no-underline",
          )}
        >
          Build from source
        </Link>
        <a
          href={RELEASES_URL}
          target="_blank"
          rel="noreferrer noopener"
          className={cn(
            buttonVariants({ variant: "outline", size: "lg" }),
            "h-10 gap-2 rounded-lg px-4 text-sm font-semibold no-underline",
          )}
        >
          Watch GitHub releases
          <ExternalLink className="size-4" aria-hidden="true" />
        </a>
      </div>
    </div>
  );
}
