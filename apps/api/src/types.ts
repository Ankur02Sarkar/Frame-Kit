export const SUPPORTED_TARGETS = [
  "macos-arm64",
  "macos-x64",
  "windows-x64",
  "linux-x64",
  "linux-arm64",
] as const;

export type ReleaseTarget = (typeof SUPPORTED_TARGETS)[number];

export type AssetFormat =
  "dmg" | "app-zip" | "zip" | "msix" | "deb" | "tar-gz" | "appimage" | "setup";

export interface NormalizedAsset {
  name: string;
  target: ReleaseTarget;
  format: AssetFormat;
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

export interface ApiErrorBody {
  ok: false;
  error: {
    code: string;
    message: string;
    hint?: string;
    retryAfter?: number;
    supported?: readonly string[];
  };
}
