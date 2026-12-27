export const TARGET_IDS = [
  "macos-arm64",
  "macos-x64",
  "windows-x64",
  "linux-x64",
  "linux-arm64",
] as const;

export type TargetId = (typeof TARGET_IDS)[number];

export interface TargetSpec {
  id: TargetId;
  label: string;
  shortLabel: string;
  os: "macOS" | "Windows" | "Linux";
  arch: string;
  requirements: string;
  note: string;
}

export const TARGET_SPECS: Record<TargetId, TargetSpec> = {
  "macos-arm64": {
    id: "macos-arm64",
    label: "macOS — Apple Silicon",
    shortLabel: "macOS Apple Silicon",
    os: "macOS",
    arch: "arm64",
    requirements: "macOS 13 Ventura or later · Apple Silicon (M-series)",
    note: "Signed/notarized when release secrets are configured; otherwise unsigned.",
  },
  "macos-x64": {
    id: "macos-x64",
    label: "macOS — Intel",
    shortLabel: "macOS Intel",
    os: "macOS",
    arch: "x86_64",
    requirements: "macOS 13 Ventura or later · Intel Mac",
    note: "Intel builds are available alongside Apple Silicon.",
  },
  "windows-x64": {
    id: "windows-x64",
    label: "Windows — x64",
    shortLabel: "Windows x64",
    os: "Windows",
    arch: "x64",
    requirements: "Windows 10 or 11 · x64 processor",
    note: "Portable .zip and .msix packages; Windows signing only when secrets exist.",
  },
  "linux-x64": {
    id: "linux-x64",
    label: "Linux — x64",
    shortLabel: "Linux x64",
    os: "Linux",
    arch: "x86_64",
    requirements: "Modern x64 Linux desktop (Ubuntu 22.04+ tested)",
    note: ".tar.gz and .deb packages; GTK/WebKit-era desktop libraries as documented.",
  },
  "linux-arm64": {
    id: "linux-arm64",
    label: "Linux — arm64",
    shortLabel: "Linux arm64",
    os: "Linux",
    arch: "arm64",
    requirements: "Modern arm64 Linux desktop",
    note: "Experimental arm64 build alongside x64.",
  },
};

export interface NavigatorLike {
  userAgent?: string;
  platform?: string;
  userAgentData?: { platform?: string; architecture?: string };
}

export interface DetectedPlatform {
  osFamily: "macos" | "windows" | "linux" | "other";
  target: TargetId | null;
  label: string;
  note: string;
}

/**
 * Detects a best-guess download target from browser hints. macOS defaults to Apple Silicon
 * because most current Macs are arm64; Intel users can pick the alternate platform.
 */
export function detectPlatform(nav: NavigatorLike = {}): DetectedPlatform {
  const platform = (
    nav.userAgentData?.platform ??
    nav.platform ??
    ""
  ).toLowerCase();
  const ua = (nav.userAgent ?? "").toLowerCase();
  const archHint = (nav.userAgentData?.architecture ?? "").toLowerCase();
  const isMobileOrTablet = /iphone|ipad|ipod|android/.test(ua);

  if (isMobileOrTablet) {
    return {
      osFamily: "other",
      target: null,
      label: "Desktop only",
      note: "Framekit is a desktop app for macOS, Windows and Linux. Pick a build for your computer.",
    };
  }
  const macLike = platform.includes("mac") || /macintosh|mac os x/.test(ua);
  const windowsLike = platform.includes("win") || /windows|win64/.test(ua);
  const linuxLike = platform.includes("linux") || /linux|x11/.test(ua);

  if (macLike) {
    const intel = archHint.includes("x86") || archHint.includes("x64");
    const target: TargetId = intel ? "macos-x64" : "macos-arm64";
    return {
      osFamily: "macos",
      target,
      label: TARGET_SPECS[target].shortLabel,
      note: intel
        ? "Detected Intel Mac."
        : "Detected macOS — assuming Apple Silicon. On an Intel Mac choose the Intel build.",
    };
  }
  if (windowsLike) {
    return {
      osFamily: "windows",
      target: "windows-x64",
      label: TARGET_SPECS["windows-x64"].shortLabel,
      note: "Detected Windows x64.",
    };
  }
  if (linuxLike) {
    const arm = archHint.includes("arm") || /aarch64|arm64/.test(ua);
    const target: TargetId = arm ? "linux-arm64" : "linux-x64";
    return {
      osFamily: "linux",
      target,
      label: TARGET_SPECS[target].shortLabel,
      note: "Detected Linux desktop.",
    };
  }
  return {
    osFamily: "other",
    target: null,
    label: "Choose your platform",
    note: "We could not detect your operating system. Pick a download below.",
  };
}

export function alternateTargets(primary: TargetId | null): TargetId[] {
  return TARGET_IDS.filter((target) => target !== primary);
}
