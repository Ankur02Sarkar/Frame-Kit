import type {
  AssetFormat,
  NormalizedAsset,
  NormalizedRelease,
  ReleaseTarget,
} from "./types.ts";
import { SUPPORTED_TARGETS } from "./types.ts";

export interface GitHubAsset {
  name?: unknown;
  size?: unknown;
  browser_download_url?: unknown;
  url?: unknown;
}

export interface GitHubRelease {
  tag_name?: unknown;
  name?: unknown;
  draft?: unknown;
  prerelease?: unknown;
  html_url?: unknown;
  body?: unknown;
  published_at?: unknown;
  created_at?: unknown;
  assets?: unknown;
}

function isSupportedTarget(value: string): value is ReleaseTarget {
  return (SUPPORTED_TARGETS as readonly string[]).includes(value);
}

export function detectFormat(name: string): AssetFormat | null {
  const lower = name.toLowerCase();
  if (lower.endsWith(".app.zip")) return "app-zip";
  if (lower.endsWith(".dmg")) return "dmg";
  if (lower.endsWith(".msix")) return "msix";
  if (lower.endsWith(".deb")) return "deb";
  if (lower.endsWith(".tar.gz")) return "tar-gz";
  if (lower.endsWith(".appimage")) return "appimage";
  if (lower.endsWith("-setup.exe")) return "setup";
  if (lower.endsWith(".zip")) return "zip";
  return null;
}

/**
 * Maps Rune bundle filenames to the canonical Framekit release targets.
 * Examples: framekit-desktop-macos-x86_64.dmg, framekit-desktop-macos-aarch64.app.zip,
 * framekit-desktop-windows-x86_64.msix, framekit-desktop-linux-x86_64.tar.gz,
 * framekit-desktop_0.1.0_amd64.deb.
 */
export function detectTarget(
  name: string,
  format: AssetFormat | null,
): ReleaseTarget | null {
  const lower = name.toLowerCase();
  const hasArm = /aarch64|arm64|armv8/.test(lower);
  const hasX64 = /x86_64|x86-64|x64|amd64/.test(lower);

  if (
    lower.includes("macos") ||
    lower.includes("darwin") ||
    lower.includes("osx")
  ) {
    if (hasArm) return "macos-arm64";
    if (hasX64) return "macos-x64";
    return null;
  }
  if (
    lower.includes("windows") ||
    lower.includes("win32") ||
    lower.includes("win64")
  ) {
    if (hasX64) return "windows-x64";
    return null;
  }
  if (lower.includes("linux")) {
    if (hasArm) return "linux-arm64";
    if (hasX64) return "linux-x64";
    return null;
  }
  // Debian packages use a package name without a platform token plus a Debian arch suffix.
  if (format === "deb") {
    if (/_arm64\.deb$/.test(lower)) return "linux-arm64";
    if (/_amd64\.deb$/.test(lower)) return "linux-x64";
  }
  return null;
}

/** Extracts the manifest checksum map from a release-manifest.json payload. */
export function parseManifestChecksums(payload: unknown): Map<string, string> {
  const map = new Map<string, string>();
  if (!payload || typeof payload !== "object") return map;
  const artifacts = (payload as { artifacts?: unknown }).artifacts;
  if (!Array.isArray(artifacts)) return map;
  for (const item of artifacts) {
    if (!item || typeof item !== "object") continue;
    const record = item as { name?: unknown; sha256?: unknown };
    if (typeof record.name === "string" && typeof record.sha256 === "string") {
      map.set(record.name, record.sha256);
    }
  }
  return map;
}

export function normalizeAsset(
  raw: GitHubAsset,
  manifestSha?: Map<string, string>,
): NormalizedAsset | null {
  if (typeof raw.name !== "string") return null;
  const name = raw.name;
  const lower = name.toLowerCase();
  if (lower.endsWith(".sha256") || lower === "release-manifest.json")
    return null;
  const format = detectFormat(name);
  if (!format) return null;
  const target = detectTarget(name, format);
  if (!target || !isSupportedTarget(target)) return null;
  const url =
    typeof raw.browser_download_url === "string"
      ? raw.browser_download_url
      : typeof raw.url === "string"
        ? raw.url
        : "";
  if (!url.startsWith("https://")) return null;
  const size =
    typeof raw.size === "number" && Number.isFinite(raw.size) ? raw.size : 0;
  return {
    name,
    target,
    format,
    size,
    sha256: manifestSha?.get(name) ?? null,
    downloadUrl: url,
  };
}

export function normalizeRelease(
  raw: GitHubRelease,
  manifestSha?: Map<string, string>,
): NormalizedRelease | null {
  if (raw.draft === true || raw.prerelease === true) return null;
  if (typeof raw.tag_name !== "string" || raw.tag_name.trim().length === 0)
    return null;
  const tag = raw.tag_name.trim();
  const version = tag.replace(/^v/i, "");
  const assetsRaw = Array.isArray(raw.assets)
    ? (raw.assets as GitHubAsset[])
    : [];
  const assets = assetsRaw
    .map((asset) => normalizeAsset(asset, manifestSha))
    .filter((asset): asset is NormalizedAsset => asset !== null)
    .sort(
      (a, b) =>
        a.target.localeCompare(b.target) ||
        formatPreference(a.format) - formatPreference(b.format),
    );
  const htmlUrl =
    typeof raw.html_url === "string" && raw.html_url.startsWith("https://")
      ? raw.html_url
      : `https://github.com/Ankur02Sarkar/Frame-Kit/releases/tag/${encodeURIComponent(tag)}`;
  return {
    version,
    tag,
    name:
      typeof raw.name === "string" && raw.name.trim()
        ? raw.name.trim()
        : `Framekit ${version}`,
    publishedAt:
      typeof raw.published_at === "string"
        ? raw.published_at
        : typeof raw.created_at === "string"
          ? raw.created_at
          : "",
    htmlUrl,
    notes: typeof raw.body === "string" ? raw.body : "",
    assets,
  };
}

const FORMAT_PREFERENCE: Record<AssetFormat, number> = {
  dmg: 0,
  "app-zip": 1,
  msix: 2,
  zip: 3,
  "tar-gz": 4,
  deb: 5,
  appimage: 6,
  setup: 7,
};

function formatPreference(format: AssetFormat): number {
  return FORMAT_PREFERENCE[format];
}

export function normalizeReleases(rawList: unknown): NormalizedRelease[] {
  if (!Array.isArray(rawList)) return [];
  return rawList
    .map((item) => normalizeRelease(item as GitHubRelease))
    .filter((release): release is NormalizedRelease => release !== null)
    .sort((a, b) => b.publishedAt.localeCompare(a.publishedAt));
}
