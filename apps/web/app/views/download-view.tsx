import {
  Check,
  Copy,
  Download,
  ExternalLink,
  FolderGit2,
  Info,
  Monitor,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  TriangleAlert,
} from "lucide-react";
import { useEffect, useState } from "react";
import { Link } from "react-router";
import { Callout } from "~/components/site/ui";
import { buttonVariants } from "~/components/ui/button";
import {
  assetsForTarget,
  downloadUrl,
  type LatestReleaseResult,
  primaryAsset,
} from "~/lib/api";
import {
  alternateTargets,
  type DetectedPlatform,
  detectPlatform,
  TARGET_IDS,
  TARGET_SPECS,
  type TargetId,
} from "~/lib/platform";
import {
  assetFileNameFromUrl,
  formatBytes,
  formatDate,
  GITHUB_URL,
  ISSUES_URL,
  RELEASES_URL,
  shortSha,
} from "~/lib/site";
import { cn } from "~/lib/utils";

interface DownloadViewProps {
  apiOrigin: string;
  result: LatestReleaseResult;
  initialPlatform: DetectedPlatform;
}

function CopyButton({
  value,
  label = "Copy",
}: {
  value: string;
  label?: string;
}) {
  const [copied, setCopied] = useState(false);
  return (
    <button
      type="button"
      className="inline-flex h-7 items-center gap-1.5 rounded-md border border-line bg-surface px-2 font-mono text-[10.5px] text-ink-muted transition-colors hover:border-line-strong hover:text-ink"
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(value);
          setCopied(true);
          window.setTimeout(() => setCopied(false), 1600);
        } catch {
          setCopied(false);
        }
      }}
      aria-label={`${label} ${value}`}
    >
      {copied ? (
        <Check className="size-3 text-mint" aria-hidden="true" />
      ) : (
        <Copy className="size-3" aria-hidden="true" />
      )}
      {copied ? "Copied" : label}
    </button>
  );
}

function PlatformBadge({ target }: { target: TargetId }) {
  return <span className="chip">{TARGET_SPECS[target].shortLabel}</span>;
}

export function DownloadView({
  apiOrigin,
  result,
  initialPlatform,
}: DownloadViewProps) {
  const [platform, setPlatform] = useState<DetectedPlatform>(initialPlatform);

  useEffect(() => {
    const uaData = (
      navigator as Navigator & {
        userAgentData?: { platform?: string; architecture?: string };
      }
    ).userAgentData;
    setPlatform(
      detectPlatform({
        userAgent: navigator.userAgent,
        platform: navigator.platform,
        userAgentData: uaData,
      }),
    );
  }, []);

  return (
    <>
      <section className="hero-surface border-b border-line">
        <div className="site-container py-16 sm:py-20">
          <div className="eyebrow mb-4">
            <Download className="size-3.5" aria-hidden="true" />
            Download Framekit
          </div>
          <h1 className="page-title max-w-3xl">Get the desktop studio.</h1>
          <p className="mt-5 max-w-2xl text-[16px] leading-relaxed text-ink-muted">
            Framekit runs natively on macOS, Windows and Linux. The installer
            bundles the app and its Node runtime; the video engine (Chrome
            headless shell + FFmpeg) and the optional Kokoro voice model are
            downloaded on demand with checksum verification.
          </p>
          <div className="mt-7 flex flex-wrap gap-2">
            <span className="chip chip-accent">
              <Sparkles className="size-3" aria-hidden="true" /> Real releases
              from GitHub
            </span>
            <span className="chip">
              <ShieldCheck className="size-3" aria-hidden="true" /> Harness CLIs
              are user-provided
            </span>
            <span className="chip">
              <Monitor className="size-3" aria-hidden="true" /> Desktop only
            </span>
          </div>
        </div>
      </section>

      <section className="site-container py-12 sm:py-16">
        {result.state === "ok" ? (
          <ReleaseDownloadCard
            apiOrigin={apiOrigin}
            result={result}
            platform={platform}
          />
        ) : result.state === "empty" ? (
          <EmptyReleaseCard />
        ) : (
          <ErrorReleaseCard message={result.message} />
        )}

        <div className="mt-14 grid gap-4 lg:grid-cols-3">
          <article className="panel p-5">
            <h2 className="text-base font-semibold text-ink">macOS</h2>
            <p className="mt-2 text-sm leading-relaxed text-ink-muted">
              macOS 13 Ventura or later. Apple Silicon builds are primary; an
              Intel build is published alongside. First launch of an unsigned
              build requires the standard macOS “Open Anyway” step in System
              Settings → Privacy &amp; Security.
            </p>
          </article>
          <article className="panel p-5">
            <h2 className="text-base font-semibold text-ink">Windows</h2>
            <p className="mt-2 text-sm leading-relaxed text-ink-muted">
              Windows 10 or 11, x64. The release includes a portable folder/zip
              and an MSIX package. Signing is applied only when the release
              workflow has the Windows signing secrets.
            </p>
          </article>
          <article className="panel p-5">
            <h2 className="text-base font-semibold text-ink">Linux</h2>
            <p className="mt-2 text-sm leading-relaxed text-ink-muted">
              x64 and arm64 tarballs plus a Debian package for x64. Desktop
              libraries such as libxkbcommon and libwayland-client are required
              by the GUI toolkit.
            </p>
          </article>
        </div>

        <div className="mt-10 grid gap-4 lg:grid-cols-2">
          <Callout>
            <strong className="text-ink">What you install first:</strong>{" "}
            Framekit itself, then connect an installed coding-agent CLI
            (OpenCode, Claude Code, Antigravity or Codex). The agent binaries
            and their sign-in are never bundled — Framekit detects them on your
            machine and opens Terminal for the harness’s own login command.
          </Callout>
          <Callout>
            <strong className="text-ink">Verified downloads:</strong> the video
            engine components (Chrome for Testing headless shell and
            FFmpeg/FFprobe) and Kokoro-82M are pinned per platform, downloaded
            on demand and checked against SHA-256 hashes before use.
          </Callout>
        </div>
      </section>
    </>
  );
}

function ReleaseDownloadCard({
  apiOrigin,
  result,
  platform,
}: {
  apiOrigin: string;
  result: Extract<LatestReleaseResult, { state: "ok" }>;
  platform: DetectedPlatform;
}) {
  const { release } = result;
  const targetsWithAssets = TARGET_IDS.filter((target) =>
    release.assets.some((asset) => asset.target === target),
  );
  const [selected, setSelected] = useState<TargetId | null>(platform.target);
  const fallbackTarget = targetsWithAssets[0] ?? null;
  const effectiveTarget =
    selected && targetsWithAssets.includes(selected)
      ? selected
      : fallbackTarget;
  const asset = effectiveTarget ? primaryAsset(release, effectiveTarget) : null;
  const targetAssets = effectiveTarget
    ? assetsForTarget(release, effectiveTarget)
    : [];
  const alternates = alternateTargets(platform.target);

  return (
    <div className="grid gap-6 lg:grid-cols-[1.15fr_0.85fr]">
      <div className="panel overflow-hidden">
        <div className="flex flex-wrap items-start justify-between gap-4 border-b border-line p-6 sm:p-7">
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <span className="chip chip-accent">Latest release</span>
              <span className="chip">v{release.version}</span>
              <span className="chip">{formatDate(release.publishedAt)}</span>
            </div>
            <h2 className="mt-3 text-2xl font-bold tracking-[-0.025em] text-ink">
              {release.name}
            </h2>
            <p className="mt-1 font-mono text-[11px] text-ink-faint">
              {release.tag}
            </p>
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
        </div>

        <div className="p-6 sm:p-7">
          {effectiveTarget && asset ? (
            <>
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-sm font-semibold text-ink">
                  Recommended for you
                </span>
                <PlatformBadge target={effectiveTarget} />
                {platform.target ? (
                  <span className="text-xs text-ink-faint">
                    {platform.osFamily === "other" ? "" : platform.note}
                  </span>
                ) : null}
              </div>
              <a
                href={downloadUrl(apiOrigin, effectiveTarget)}
                className={cn(
                  buttonVariants({ size: "lg" }),
                  "mt-4 h-12 w-full justify-center gap-2 rounded-lg text-[15px] font-semibold no-underline sm:w-auto sm:px-6",
                )}
              >
                <Download className="size-4" aria-hidden="true" />
                Download for {TARGET_SPECS[effectiveTarget].shortLabel}
              </a>
              <dl className="mt-5 grid gap-2 rounded-lg border border-line bg-surface-raised p-4 text-[12.5px]">
                <div className="flex items-start justify-between gap-4">
                  <dt className="text-ink-faint">File</dt>
                  <dd className="break-all text-right font-mono text-[11.5px] text-ink">
                    {assetFileNameFromUrl(asset.downloadUrl)}
                  </dd>
                </div>
                <div className="flex items-center justify-between gap-4">
                  <dt className="text-ink-faint">Size</dt>
                  <dd className="font-mono text-[11.5px] text-ink">
                    {formatBytes(asset.size)}
                  </dd>
                </div>
                <div className="flex items-start justify-between gap-4">
                  <dt className="text-ink-faint">SHA-256</dt>
                  <dd className="flex flex-wrap items-center justify-end gap-2">
                    {asset.sha256 ? (
                      <>
                        <code className="break-all text-right font-mono text-[11px] text-ink">
                          {shortSha(asset.sha256)}
                        </code>
                        <CopyButton
                          value={asset.sha256}
                          label="Copy full hash"
                        />
                      </>
                    ) : (
                      <span className="text-ink-faint">
                        See release asset .sha256 / manifest
                      </span>
                    )}
                  </dd>
                </div>
                <div className="flex items-start justify-between gap-4">
                  <dt className="text-ink-faint">Requirements</dt>
                  <dd className="max-w-[70%] text-right text-ink-muted">
                    {TARGET_SPECS[effectiveTarget].requirements}
                  </dd>
                </div>
              </dl>
              {targetAssets.length > 1 ? (
                <p className="mt-3 flex flex-wrap items-center gap-2 text-xs text-ink-faint">
                  Other formats for this platform:
                  {targetAssets.map((item) => (
                    <a
                      key={item.name}
                      href={item.downloadUrl}
                      target="_blank"
                      rel="noreferrer noopener"
                      className="font-mono text-[11px] text-ember underline decoration-ember/40 underline-offset-4"
                    >
                      {item.format} ({formatBytes(item.size)})
                    </a>
                  ))}
                </p>
              ) : null}

              <div className="mt-6 border-t border-line pt-5">
                <h3 className="text-sm font-semibold text-ink">
                  Choose another platform
                </h3>
                <p className="mt-1 text-xs text-ink-faint">
                  Detected: {platform.label}. Select the build that matches your
                  computer.
                </p>
                <div className="mt-3 grid gap-2 smooth">
                  {TARGET_IDS.map((target) => {
                    const available = targetsWithAssets.includes(target);
                    const active = target === effectiveTarget;
                    return (
                      <button
                        key={target}
                        type="button"
                        disabled={!available}
                        onClick={() => setSelected(target)}
                        className={cn(
                          "flex items-center justify-between gap-3 rounded-lg border px-3.5 py-2.5 text-left text-sm transition-colors",
                          active
                            ? "border-ember/60 bg-[var(--fk-color-accent-soft)] text-ink"
                            : "border-line bg-surface text-ink-muted hover:border-line-strong hover:text-ink",
                          !available &&
                            "cursor-not-allowed opacity-45 hover:border-line",
                        )}
                      >
                        <span className="font-medium">
                          {TARGET_SPECS[target].label}
                        </span>
                        <span className="font-mono text-[10.5px] text-ink-faint">
                          {available
                            ? TARGET_SPECS[target].arch
                            : "Not in this release"}
                        </span>
                      </button>
                    );
                  })}
                </div>
                {alternates.length > 0 && platform.target ? (
                  <p className="mt-2 font-mono text-[10.5px] text-ink-faint">
                    Detected target: {platform.target}
                  </p>
                ) : null}
              </div>
            </>
          ) : (
            <div className="rounded-lg border border-line bg-surface-raised p-5">
              <div className="flex items-center gap-2 text-sm font-semibold text-ink">
                <Info className="size-4 text-ember" aria-hidden="true" />
                No platform installers are attached to this release yet.
              </div>
              <p className="mt-2 text-sm leading-relaxed text-ink-muted">
                The release exists, but its assets do not match the supported
                Framekit targets. Check the GitHub release page or build from
                source.
              </p>
            </div>
          )}
        </div>
      </div>

      <aside className="flex flex-col gap-4">
        <div className="panel p-6">
          <div className="eyebrow mb-3">Release notes</div>
          <div className="max-h-[300px] overflow-y-auto pr-1">
            <ReleaseNotesPreview notes={release.notes} />
          </div>
          <Link
            to="/changelog"
            className="link-arrow mt-4 text-sm no-underline"
          >
            Full changelog <span aria-hidden="true">→</span>
          </Link>
        </div>
        <div className="panel p-6">
          <div className="eyebrow mb-3">All downloads</div>
          <ul className="grid gap-2.5 text-sm">
            {release.assets.map((item) => (
              <li
                key={item.name}
                className="flex items-center justify-between gap-3"
              >
                <a
                  href={item.downloadUrl}
                  target="_blank"
                  rel="noreferrer noopener"
                  className="truncate font-mono text-[11px] text-ink-muted underline decoration-line underline-offset-4 hover:text-ink"
                >
                  {item.name}
                </a>
                <span className="shrink-0 font-mono text-[10.5px] text-ink-faint">
                  {formatBytes(item.size)}
                </span>
              </li>
            ))}
          </ul>
          {release.assets.length === 0 ? (
            <p className="text-sm text-ink-muted">No assets attached.</p>
          ) : null}
        </div>
        <div className="rounded-xl border border-line bg-surface-raised p-5">
          <div className="flex items-start gap-3">
            <ShieldCheck
              className="mt-0.5 size-4 shrink-0 text-mint"
              aria-hidden="true"
            />
            <p className="text-xs leading-relaxed text-ink-muted">
              Downloads redirect to the GitHub release asset. Verify checksums
              against the release’s{" "}
              <code className="font-mono text-[11px] text-ink">.sha256</code>{" "}
              files or{" "}
              <code className="font-mono text-[11px] text-ink">
                release-manifest.json
              </code>
              .
            </p>
          </div>
        </div>
      </aside>
    </div>
  );
}

function ReleaseNotesPreview({ notes }: { notes: string }) {
  const trimmed = notes.trim();
  if (!trimmed) {
    return (
      <p className="text-sm text-ink-muted">
        No release notes were provided for this release.
      </p>
    );
  }
  const lines = trimmed
    .split(/\r?\n/)
    .map((line) => line.replace(/^#+\s*/, "").replace(/^[-*]\s+/, "• "))
    .filter((line) => line.trim().length > 0)
    .slice(0, 12);
  return (
    <ul className="grid gap-2 text-sm leading-relaxed text-ink-muted">
      {lines.map((line) => (
        <li key={line}>{line}</li>
      ))}
    </ul>
  );
}

function EmptyReleaseCard() {
  return (
    <div className="panel relative overflow-hidden p-7 sm:p-10">
      <div className="eyebrow mb-3">
        <FolderGit2 className="size-3.5" aria-hidden="true" />
        Pre-release
      </div>
      <h2 className="section-title max-w-2xl">No public release yet.</h2>
      <p className="mt-4 max-w-2xl text-[15px] leading-relaxed text-ink-muted">
        Framekit’s installers are published through the GitHub release workflow.
        Until the first release is published, you can build the desktop app from
        source or watch the repository for release announcements.
      </p>
      <div className="mt-6 flex flex-wrap gap-3">
        <Link
          to="/docs#build-from-source"
          className={cn(
            buttonVariants({ size: "lg" }),
            "h-10 gap-2 rounded-lg px-4 text-sm font-semibold no-underline",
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
        <a
          href={GITHUB_URL}
          target="_blank"
          rel="noreferrer noopener"
          className="inline-flex h-10 items-center gap-2 rounded-lg px-3 text-sm font-medium text-ink-muted no-underline hover:text-ink"
        >
          <ExternalLink className="size-4" aria-hidden="true" />
          Open repository
        </a>
      </div>
      <p className="mt-5 max-w-2xl text-xs leading-relaxed text-ink-faint">
        This page never shows placeholder or fabricated download links. When a
        release is published, this card is replaced with the real version, date,
        notes, checksums and platform installers from the release API.
      </p>
    </div>
  );
}

function ErrorReleaseCard({ message }: { message: string }) {
  return (
    <div className="panel border-[color-mix(in_srgb,var(--fk-color-warning)_45%,var(--fk-color-border))] p-7 sm:p-10">
      <div className="flex items-start gap-4">
        <span className="icon-tile border-[color-mix(in_srgb,var(--fk-color-warning)_40%,transparent)] text-[var(--fk-color-warning)]">
          <TriangleAlert className="size-[18px]" aria-hidden="true" />
        </span>
        <div className="min-w-0">
          <div className="eyebrow mb-2 text-[var(--fk-color-warning)]">
            Release service unavailable
          </div>
          <h2 className="section-title">
            We couldn’t load the latest release.
          </h2>
          <p className="mt-3 max-w-xl text-[15px] leading-relaxed text-ink-muted">
            {message}
          </p>
          <p className="mt-2 max-w-xl text-sm leading-relaxed text-ink-faint">
            This is usually a temporary upstream or network issue. You can retry
            or open the GitHub releases page directly.
          </p>
          <div className="mt-5 flex flex-wrap gap-3">
            <Link
              to="/download"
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
            <a
              href={ISSUES_URL}
              target="_blank"
              rel="noreferrer noopener"
              className="inline-flex h-10 items-center gap-2 rounded-lg px-3 text-sm font-medium text-ink-muted no-underline hover:text-ink"
            >
              Report a problem
            </a>
          </div>
        </div>
      </div>
    </div>
  );
}
