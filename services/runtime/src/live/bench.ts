// Phase 8b live-preview performance/fidelity gate benchmark.
// Run: node scripts/bench-live-preview.mjs [--chrome PATH] [--ffmpeg PATH] [--out FILE]

import { spawnSync } from "node:child_process";
import {
  accessSync,
  existsSync,
  constants as fsConstants,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import {
  type LiveFrameInfo,
  type LiveOpenInfo,
  LivePreviewSession,
} from "./preview.ts";

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = resolve(HERE, "../../../..");

interface Fixture {
  id: string;
  dir: string;
  compositionWidth: number;
  compositionHeight: number;
  outputWidth: number;
  outputHeight: number;
  duration: number;
  times: number[];
  reference: boolean;
}

const DEFAULT_FIXTURES: Fixture[] = [
  {
    id: "render",
    dir: "test-fixtures/projects/render",
    compositionWidth: 640,
    compositionHeight: 360,
    outputWidth: 640,
    outputHeight: 360,
    duration: 2,
    times: [0.0, 0.25, 0.5, 0.9, 1.4, 1.8],
    reference: true,
  },
  {
    id: "tracks",
    dir: "test-fixtures/projects/tracks",
    compositionWidth: 1920,
    compositionHeight: 1080,
    outputWidth: 960,
    outputHeight: 540,
    duration: 4,
    times: [0.0, 0.5, 1.2, 2.2, 3.0, 3.8],
    // The tracks fixture is a parser/media fixture (overlapping lanes, unresolved expression);
    // HyperFrames snapshot renders it blank, so fidelity is measured on render + launch-promo.
    reference: false,
  },
  {
    id: "launch-promo",
    dir: "apps/desktop/resources/templates/launch-promo",
    compositionWidth: 1920,
    compositionHeight: 1080,
    outputWidth: 960,
    outputHeight: 540,
    duration: 20,
    times: [0.5, 2.0, 4.0, 7.0, 11.0, 15.0, 18.0],
    reference: true,
  },
];

const THRESHOLDS = {
  medianCaptureMs: 150,
  p95CaptureMs: 350,
  minAveragePsnrDb: 25,
  minFixtureAveragePsnrDb: 21,
  minAverageSsim: 0.93,
  minFixtureSsim: 0.92,
  maxAverageCpuPercent: 150,
  maxPeakRssMb: 900,
};

function parseArgs(argv: string[]): Map<string, string | true> {
  const flags = new Map<string, string | true>();
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (!arg?.startsWith("--")) continue;
    const key = arg.slice(2);
    const next = argv[i + 1];
    if (next !== undefined && !next.startsWith("--")) {
      flags.set(key, next);
      i += 1;
    } else {
      flags.set(key, true);
    }
  }
  return flags;
}

function isExecutable(path: string): boolean {
  try {
    accessSync(path, fsConstants.X_OK);
    return statSync(path).isFile();
  } catch {
    return false;
  }
}

function findFileRecursive(
  dir: string,
  name: string,
  depth = 0,
): string | null {
  if (depth > 8 || !existsSync(dir)) return null;
  let entries: string[];
  try {
    entries = readdirSync(dir);
  } catch {
    return null;
  }
  for (const entry of entries) {
    const path = join(dir, entry);
    let stat: ReturnType<typeof statSync>;
    try {
      stat = statSync(path);
    } catch {
      continue;
    }
    if (stat.isFile() && entry === name && isExecutable(path)) return path;
  }
  for (const entry of entries) {
    const path = join(dir, entry);
    try {
      if (!statSync(path).isDirectory()) continue;
    } catch {
      continue;
    }
    const found = findFileRecursive(path, name, depth + 1);
    if (found) return found;
  }
  return null;
}

function findChrome(explicit: string | undefined): string | null {
  const candidates = [
    explicit,
    process.env.FRAMEKIT_CHROME_PATH,
    process.env.HYPERFRAMES_BROWSER_PATH,
    process.env.CHROME_PATH,
  ].filter(
    (value): value is string => typeof value === "string" && value.length > 0,
  );
  for (const candidate of candidates) {
    if (isExecutable(candidate)) return candidate;
  }
  const home = process.env.HOME ?? "";
  const frameHome = process.env.FRAMEKIT_HOME;
  const roots = [
    join(home, ".cache", "hyperframes", "chrome"),
    ...(frameHome ? [join(frameHome, "runtime", "components")] : []),
  ];
  const names = [
    "chrome-headless-shell",
    "chrome-headless-shell.exe",
    "chrome",
    "Google Chrome for Testing",
  ];
  for (const root of roots) {
    for (const name of names) {
      const found = findFileRecursive(root, name);
      if (found) return found;
    }
  }
  for (const path of [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
  ]) {
    if (isExecutable(path)) return path;
  }
  return null;
}

function findFfmpeg(explicit: string | undefined): string | null {
  const candidates = [
    explicit,
    process.env.FRAMEKIT_FFMPEG_PATH,
    process.env.HYPERFRAMES_FFMPEG_PATH,
    "ffmpeg",
    "/opt/homebrew/bin/ffmpeg",
    "/usr/local/bin/ffmpeg",
  ].filter(
    (value): value is string => typeof value === "string" && value.length > 0,
  );
  for (const candidate of candidates) {
    const run = spawnSync(candidate, ["-version"], { encoding: "utf8" });
    if (run.status === 0) return candidate;
  }
  return null;
}

function hyperframesCli(): string {
  return resolve(HERE, "../../node_modules/hyperframes/bin/hyperframes.mjs");
}

function makeReferenceFrames(
  fixture: Fixture,
  chrome: string,
  outRoot: string,
): { ok: boolean; frames: Map<number, string>; error?: string } {
  const outDir = join(outRoot, fixture.id);
  mkdirSync(outDir, { recursive: true });
  const configDir = join(outDir, "hf-config");
  mkdirSync(configDir, { recursive: true });
  const env: NodeJS.ProcessEnv = {
    ...process.env,
    HYPERFRAMES_BROWSER_PATH: chrome,
    HYPERFRAMES_CONFIG_DIR: configDir,
    HYPERFRAMES_CACHE_DIR: join(outDir, "hf-cache"),
    HYPERFRAMES_NO_UPDATE_CHECK: "1",
    HYPERFRAMES_NO_TELEMETRY: "1",
    HYPERFRAMES_NO_AUTO_INSTALL: "1",
    HYPERFRAMES_NO_PREVIEW_DISCOVERY: "1",
    HYPERFRAMES_SKIP_SKILLS: "1",
  };
  const run = spawnSync(
    process.execPath,
    [
      hyperframesCli(),
      "snapshot",
      resolve(REPO_ROOT, fixture.dir),
      "--at",
      fixture.times.join(","),
      "--no-end",
      "--output",
      outDir,
      "--json",
      "--no-browser-gpu",
    ],
    { encoding: "utf8", env, timeout: 120_000, maxBuffer: 32 * 1024 * 1024 },
  );
  if (run.status !== 0) {
    return {
      ok: false,
      frames: new Map(),
      error: `snapshot failed (${run.status}): ${(run.stderr || run.stdout || "").slice(-800)}`,
    };
  }
  try {
    const parsed = JSON.parse(run.stdout.trim()) as {
      frames?: Array<Record<string, unknown>>;
    };
    const frames = new Map<number, string>();
    for (const frame of parsed.frames ?? []) {
      const path = typeof frame.path === "string" ? frame.path : null;
      const time =
        typeof frame.time === "number" ? frame.time : Number(frame.time);
      if (path && Number.isFinite(time) && existsSync(path)) {
        frames.set(Math.round(time * 100) / 100, path);
      }
    }
    if (frames.size === 0) {
      // Fallback: list the output folder's frame images.
      const files = readdirSync(outDir)
        .filter((name) => /\.(png|jpg|jpeg)$/i.test(name))
        .sort();
      fixture.times.forEach((time, index) => {
        const candidate = files[index];
        if (candidate)
          frames.set(Math.round(time * 100) / 100, join(outDir, candidate));
      });
    }
    return {
      ok: frames.size > 0,
      frames,
      error: frames.size > 0 ? undefined : "no reference frames",
    };
  } catch (error) {
    return {
      ok: false,
      frames: new Map(),
      error: `snapshot output unparseable: ${String(error)}`,
    };
  }
}

function compareFrames(
  ffmpeg: string,
  referencePath: string,
  livePath: string,
  width: number,
  height: number,
): { psnrDb: number | null; ssim: number | null } {
  const filter = `[0:v]scale=${width}:${height}:flags=bicubic,format=rgb24,split[r1][r2];[1:v]format=rgb24,split[l1][l2];[r1][l1]psnr;[r2][l2]ssim`;
  const run = spawnSync(
    ffmpeg,
    [
      "-hide_banner",
      "-nostats",
      "-i",
      referencePath,
      "-i",
      livePath,
      "-filter_complex",
      filter,
      "-f",
      "null",
      "-",
    ],
    { encoding: "utf8", timeout: 30_000, maxBuffer: 8 * 1024 * 1024 },
  );
  const text = `${run.stderr}\n${run.stdout}`;
  const psnrMatch = /average:([^\s]+)/.exec(text);
  let psnrDb: number | null = null;
  if (psnrMatch) {
    if (psnrMatch[1] === "inf") psnrDb = 99;
    else {
      const value = Number(psnrMatch[1]);
      if (Number.isFinite(value)) psnrDb = Math.round(value * 100) / 100;
    }
  }
  const ssimMatch = /All:([0-9.]+)/.exec(text);
  const ssim = ssimMatch
    ? Math.round(Number(ssimMatch[1]) * 10000) / 10000
    : null;
  return { psnrDb, ssim: ssim !== null && Number.isFinite(ssim) ? ssim : null };
}

function psSample(pid: number): { cpu: number; rssKb: number } | null {
  const run = spawnSync("ps", ["-o", "%cpu=,rss=", "-p", String(pid)], {
    encoding: "utf8",
  });
  if (run.status !== 0) return null;
  const line = run.stdout.trim().split("\n")[0]?.trim();
  if (!line) return null;
  const [cpuRaw, rssRaw] = line.split(/\s+/);
  const cpu = Number(cpuRaw);
  const rssKb = Number(rssRaw);
  if (!Number.isFinite(cpu) || !Number.isFinite(rssKb)) return null;
  return { cpu, rssKb };
}

function percentile(values: number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const index = Math.min(
    sorted.length - 1,
    Math.max(0, Math.ceil((p / 100) * sorted.length) - 1),
  );
  return sorted[index] ?? 0;
}

function median(values: number[]): number {
  return percentile(values, 50);
}

function round(value: number, digits = 1): number {
  const factor = 10 ** digits;
  return Math.round(value * factor) / factor;
}

interface FixtureResult {
  id: string;
  open: LiveOpenInfo | null;
  samples: number;
  captureMs: number[];
  medianMs: number;
  p95Ms: number;
  maxMs: number;
  fidelity: Array<{
    time: number;
    psnrDb: number | null;
    ssim: number | null;
    reference: string | null;
  }>;
  averagePsnrDb: number | null;
  minPsnrDb: number | null;
  averageSsim: number | null;
  minSsim: number | null;
  note?: string;
  frameBytesAverage: number;
  peakRssMb: number | null;
  averageCpuPercent: number | null;
  referenceError?: string;
  error?: string;
  passed: boolean;
  failures: string[];
}

async function runFixture(
  fixture: Fixture,
  chrome: string,
  ffmpeg: string,
  refRoot: string,
): Promise<FixtureResult> {
  const failures: string[] = [];
  const dir = resolve(REPO_ROOT, fixture.dir);
  const frameDir = join(
    tmpdir(),
    `framekit-live-bench-${fixture.id}-${Date.now().toString(36)}`,
  );
  const refs = fixture.reference
    ? makeReferenceFrames(fixture, chrome, refRoot)
    : {
        ok: false,
        frames: new Map<number, string>(),
        error: "reference disabled",
      };
  const session = new LivePreviewSession({
    chromePath: chrome,
    projectDir: dir,
    width: fixture.outputWidth,
    height: fixture.outputHeight,
    compositionWidth: fixture.compositionWidth,
    compositionHeight: fixture.compositionHeight,
    duration: fixture.duration,
    fps: 30,
    frameDir,
    runtimeScript: resolve(
      REPO_ROOT,
      "services/runtime/node_modules/hyperframes/dist/hyperframe.runtime.iife.js",
    ),
    quality: 82,
  });
  const result: FixtureResult = {
    id: fixture.id,
    open: null,
    samples: 0,
    captureMs: [],
    medianMs: 0,
    p95Ms: 0,
    maxMs: 0,
    fidelity: [],
    averagePsnrDb: null,
    minPsnrDb: null,
    averageSsim: null,
    minSsim: null,
    note:
      fixture.id === "tracks"
        ? "nested-composition runtime/latency fixture; snapshot reference renders blank"
        : undefined,
    frameBytesAverage: 0,
    peakRssMb: null,
    averageCpuPercent: null,
    referenceError: refs.ok ? undefined : refs.error,
    passed: false,
    failures,
  };
  try {
    const openStarted = performance.now();
    result.open = await session.open();
    result.open.readyMs = Math.round(performance.now() - openStarted);
    // Warm-up seek so JIT/rendering paths are ready.
    await session.seek(fixture.times[0] ?? 0);
    await session.seek(fixture.times[1] ?? 0);
    const cpuSamples: number[] = [];
    const rssSamples: number[] = [];
    const frameSizes: number[] = [];
    const psnrs: number[] = [];
    const ssims: number[] = [];
    const passes = 2;
    for (let pass = 0; pass < passes; pass += 1) {
      for (const time of fixture.times) {
        const started = performance.now();
        const frame: LiveFrameInfo = await session.seek(time);
        const wallMs = performance.now() - started;
        result.captureMs.push(
          round(frame.captureMs > 0 ? frame.captureMs : wallMs, 1),
        );
        result.samples += 1;
        frameSizes.push(frame.bytes);
        if (session.chromePid) {
          const sample = psSample(session.chromePid);
          if (sample) {
            cpuSamples.push(sample.cpu);
            rssSamples.push(sample.rssKb / 1024);
          }
        }
        if (pass === 0) {
          const key = Math.round(time * 100) / 100;
          const refPath = refs.frames.get(key) ?? null;
          let psnr: number | null = null;
          let ssim: number | null = null;
          if (refPath && existsSync(frame.framePath)) {
            const compare = compareFrames(
              ffmpeg,
              refPath,
              frame.framePath,
              fixture.outputWidth,
              fixture.outputHeight,
            );
            psnr = compare.psnrDb;
            ssim = compare.ssim;
            if (psnr !== null) psnrs.push(psnr);
            if (ssim !== null) ssims.push(ssim);
          }
          result.fidelity.push({
            time,
            psnrDb: psnr,
            ssim,
            reference: refPath,
          });
        }
      }
    }
    result.medianMs = round(median(result.captureMs), 1);
    result.p95Ms = round(percentile(result.captureMs, 95), 1);
    result.maxMs = round(Math.max(...result.captureMs, 0), 1);
    result.averagePsnrDb =
      psnrs.length > 0
        ? round(psnrs.reduce((a, b) => a + b, 0) / psnrs.length, 2)
        : null;
    result.minPsnrDb = psnrs.length > 0 ? round(Math.min(...psnrs), 2) : null;
    result.averageSsim =
      ssims.length > 0
        ? round(ssims.reduce((a, b) => a + b, 0) / ssims.length, 4)
        : null;
    result.minSsim = ssims.length > 0 ? round(Math.min(...ssims), 4) : null;
    result.frameBytesAverage =
      frameSizes.length > 0
        ? Math.round(frameSizes.reduce((a, b) => a + b, 0) / frameSizes.length)
        : 0;
    result.peakRssMb =
      rssSamples.length > 0 ? round(Math.max(...rssSamples), 1) : null;
    result.averageCpuPercent =
      cpuSamples.length > 0
        ? round(cpuSamples.reduce((a, b) => a + b, 0) / cpuSamples.length, 1)
        : null;

    if (result.medianMs >= THRESHOLDS.medianCaptureMs) {
      failures.push(
        `median capture ${result.medianMs}ms >= ${THRESHOLDS.medianCaptureMs}ms`,
      );
    }
    if (result.p95Ms >= THRESHOLDS.p95CaptureMs) {
      failures.push(
        `p95 capture ${result.p95Ms}ms >= ${THRESHOLDS.p95CaptureMs}ms`,
      );
    }
    if (fixture.reference) {
      if (!refs.ok) {
        failures.push(
          `reference snapshots unavailable: ${refs.error ?? "unknown"}`,
        );
      } else if (result.averagePsnrDb === null) {
        failures.push("no PSNR fidelity samples");
      } else {
        if (result.averagePsnrDb < THRESHOLDS.minAveragePsnrDb) {
          failures.push(
            `average PSNR ${result.averagePsnrDb} dB < ${THRESHOLDS.minAveragePsnrDb} dB`,
          );
        }
        if (result.averagePsnrDb < THRESHOLDS.minFixtureAveragePsnrDb) {
          failures.push(
            `fixture avg PSNR ${result.averagePsnrDb} dB < ${THRESHOLDS.minFixtureAveragePsnrDb} dB`,
          );
        }
        if (
          result.averageSsim === null ||
          result.averageSsim < THRESHOLDS.minAverageSsim
        ) {
          failures.push(
            `average SSIM ${result.averageSsim ?? "n/a"} < ${THRESHOLDS.minAverageSsim}`,
          );
        }
        if (
          result.averageSsim !== null &&
          result.averageSsim < THRESHOLDS.minFixtureSsim
        ) {
          failures.push(
            `fixture avg SSIM ${result.averageSsim} < ${THRESHOLDS.minFixtureSsim}`,
          );
        }
      }
    }
    if (
      result.peakRssMb !== null &&
      result.peakRssMb > THRESHOLDS.maxPeakRssMb
    ) {
      failures.push(
        `peak RSS ${result.peakRssMb} MB > ${THRESHOLDS.maxPeakRssMb} MB`,
      );
    }
    if (
      result.averageCpuPercent !== null &&
      result.averageCpuPercent > THRESHOLDS.maxAverageCpuPercent
    ) {
      failures.push(
        `average CPU ${result.averageCpuPercent}% > ${THRESHOLDS.maxAverageCpuPercent}%`,
      );
    }
    result.passed = failures.length === 0;
  } catch (error) {
    result.error = error instanceof Error ? error.message : String(error);
    result.failures.push(result.error);
  } finally {
    await session.close();
  }
  return result;
}

export async function main(
  argv: string[] = process.argv.slice(2),
): Promise<number> {
  const flags = parseArgs(argv);
  const chrome = findChrome(
    typeof flags.get("chrome") === "string"
      ? String(flags.get("chrome"))
      : undefined,
  );
  const ffmpeg = findFfmpeg(
    typeof flags.get("ffmpeg") === "string"
      ? String(flags.get("ffmpeg"))
      : undefined,
  );
  const outPath =
    typeof flags.get("out") === "string"
      ? resolve(String(flags.get("out")))
      : resolve(REPO_ROOT, "docs/live-preview-gate.json");
  if (!chrome) {
    console.error(
      "live bench: Chrome headless shell not found. Pass --chrome <path> or set HYPERFRAMES_BROWSER_PATH.",
    );
    return 2;
  }
  if (!ffmpeg) {
    console.error(
      "live bench: ffmpeg not found. Pass --ffmpeg <path> or set FRAMEKIT_FFMPEG_PATH.",
    );
    return 2;
  }
  const refRoot = mkdtempSync(join(tmpdir(), "framekit-live-ref-"));
  const results: FixtureResult[] = [];
  try {
    for (const fixture of DEFAULT_FIXTURES) {
      process.stderr.write(`live bench: ${fixture.id}…\n`);
      results.push(await runFixture(fixture, chrome, ffmpeg, refRoot));
    }
  } finally {
    try {
      rmSync(refRoot, {
        recursive: true,
        force: true,
        maxRetries: 3,
        retryDelay: 50,
      });
    } catch {
      // ignore
    }
  }
  const allCapture = results.flatMap((result) => result.captureMs);
  const fidelityValues = results
    .map((result) => result.averagePsnrDb)
    .filter((value): value is number => value !== null);
  const ssimValues = results
    .map((result) => result.averageSsim)
    .filter((value): value is number => value !== null);
  const gate = {
    passed:
      results.length > 0 &&
      results.every((result) => result.passed) &&
      median(allCapture) < THRESHOLDS.medianCaptureMs &&
      percentile(allCapture, 95) < THRESHOLDS.p95CaptureMs &&
      (fidelityValues.length === 0 ||
        fidelityValues.reduce((a, b) => a + b, 0) / fidelityValues.length >=
          THRESHOLDS.minAveragePsnrDb) &&
      (ssimValues.length === 0 ||
        ssimValues.reduce((a, b) => a + b, 0) / ssimValues.length >=
          THRESHOLDS.minAverageSsim),
    thresholds: THRESHOLDS,
    summary: {
      medianCaptureMs: round(median(allCapture), 1),
      p95CaptureMs: round(percentile(allCapture, 95), 1),
      averagePsnrDb:
        fidelityValues.length > 0
          ? round(
              fidelityValues.reduce((a, b) => a + b, 0) / fidelityValues.length,
              2,
            )
          : null,
      averageSsim:
        ssimValues.length > 0
          ? round(ssimValues.reduce((a, b) => a + b, 0) / ssimValues.length, 4)
          : null,
      fixturesPassed: results.filter((result) => result.passed).length,
      fixturesTotal: results.length,
    },
  };
  const payload = {
    schemaVersion: 1,
    generatedAt: new Date().toISOString(),
    platform: `${process.platform}-${process.arch}`,
    chromePath: basename(chrome),
    ffmpegPath: basename(ffmpeg),
    thresholds: THRESHOLDS,
    gate,
    fixtures: results,
  };
  mkdirSync(dirname(outPath), { recursive: true });
  writeFileSync(outPath, `${JSON.stringify(payload, null, 2)}\n`);
  console.log(
    `live bench: gate ${gate.passed ? "PASSED" : "FAILED"} — median ${gate.summary.medianCaptureMs} ms, p95 ${gate.summary.p95CaptureMs} ms, avg PSNR ${gate.summary.averagePsnrDb ?? "n/a"} dB, avg SSIM ${gate.summary.averageSsim ?? "n/a"} → ${outPath}`,
  );
  for (const result of results) {
    console.log(
      `  ${result.passed ? "PASS" : "FAIL"} ${result.id}: median ${result.medianMs} ms, p95 ${result.p95Ms} ms, avg PSNR ${result.averagePsnrDb ?? "n/a"} dB, avg SSIM ${result.averageSsim ?? "n/a"}, rss ${result.peakRssMb ?? "n/a"} MB, cpu ${result.averageCpuPercent ?? "n/a"}%${result.error ? `, error: ${result.error}` : ""}${result.failures.length > 0 ? ` — ${result.failures.join("; ")}` : ""}`,
    );
  }
  return gate.passed ? 0 : 1;
}

const invokedDirectly =
  process.argv[1] !== undefined &&
  existsSync(process.argv[1]) &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (invokedDirectly) {
  main().then((code) => process.exit(code));
}
