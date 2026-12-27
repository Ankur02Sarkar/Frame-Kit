export const SITE_NAME = "Framekit";
export const SITE_ORIGIN = "https://framekit.app";
export const SITE_TAGLINE =
  "The native studio for videos made with your coding-agent harness.";
export const GITHUB_URL = "https://github.com/Ankur02Sarkar/Frame-Kit";
export const RELEASES_URL = `${GITHUB_URL}/releases`;
export const ISSUES_URL = `${GITHUB_URL}/issues`;
export const DEFAULT_API_ORIGIN = "http://127.0.0.1:8787";

export const NAV_LINKS = [
  { label: "Download", to: "/download" },
  { label: "Docs", to: "/docs" },
  { label: "Templates", to: "/templates" },
  { label: "Changelog", to: "/changelog" },
] as const;

export interface MetaInput {
  title: string;
  description: string;
  path: string;
  image?: string;
}

export function metaFor({
  title,
  description,
  path,
  image = "/media/app/workspace.png",
}: MetaInput) {
  const fullTitle = title === SITE_NAME ? SITE_NAME : `${title} — ${SITE_NAME}`;
  const url = `${SITE_ORIGIN}${path}`;
  const imageUrl = image.startsWith("http") ? image : `${SITE_ORIGIN}${image}`;
  return [
    { title: fullTitle },
    { name: "description", content: description },
    { tagName: "link", rel: "canonical", href: url },
    { property: "og:type", content: "website" },
    { property: "og:site_name", content: SITE_NAME },
    { property: "og:title", content: fullTitle },
    { property: "og:description", content: description },
    { property: "og:url", content: url },
    { property: "og:image", content: imageUrl },
    { name: "twitter:card", content: "summary_large_image" },
    { name: "twitter:title", content: fullTitle },
    { name: "twitter:description", content: description },
    { name: "twitter:image", content: imageUrl },
  ];
}

export function formatDate(iso: string | null | undefined): string {
  if (!iso) return "Date unknown";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "Date unknown";
  return new Intl.DateTimeFormat("en-US", {
    year: "numeric",
    month: "short",
    day: "numeric",
    timeZone: "UTC",
  }).format(date);
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "—";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit === 0 ? 0 : value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(digits)} ${units[unit]}`;
}

export function shortSha(sha: string | null | undefined): string {
  if (!sha) return "—";
  return `${sha.slice(0, 12)}…`;
}

export function assetFileNameFromUrl(url: string): string {
  try {
    const parsed = new URL(url);
    return decodeURIComponent(parsed.pathname.split("/").pop() ?? url);
  } catch {
    return url;
  }
}
