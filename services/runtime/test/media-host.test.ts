// Media-host sidecar tests: protocol framing, lint, audio probe/waveform, real draft render,
// still frames, and fake-CLI progress/cancel behavior.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import {
  cpSync,
  existsSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { addMusicToProject, probeAudio } from "../src/audio/audio.ts";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(runtimeRoot, "../..");
const fixtures = join(repoRoot, "test-fixtures");
const hostEntry = join(runtimeRoot, "src", "media-host.ts");

interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: unknown) => void;
}

class Client {
  child = spawn(process.execPath, [hostEntry], {
    cwd: runtimeRoot,
    stdio: ["pipe", "pipe", "pipe"],
  });
  private nextId = 1;
  private pending = new Map<number, Pending>();
  notifications: Array<{ method: string; params: Record<string, unknown> }> =
    [];
  stderr = "";
  private buffer = "";

  constructor() {
    this.child.stdout.setEncoding("utf8");
    this.child.stdout.on("data", (chunk: string) => {
      this.buffer += chunk;
      let newline = this.buffer.indexOf("\n");
      while (newline >= 0) {
        const line = this.buffer.slice(0, newline);
        this.buffer = this.buffer.slice(newline + 1);
        newline = this.buffer.indexOf("\n");
        if (!line.trim()) continue;
        const message = JSON.parse(line) as {
          id?: number;
          result?: unknown;
          error?: { code: number; message: string; data?: unknown };
          method?: string;
          params?: Record<string, unknown>;
        };
        if (typeof message.id === "number") {
          const pending = this.pending.get(message.id);
          if (!pending) continue;
          this.pending.delete(message.id);
          if (message.error) {
            const error = new Error(message.error.message) as Error & {
              code?: number;
              data?: unknown;
            };
            error.code = message.error.code;
            error.data = message.error.data;
            pending.reject(error);
          } else {
            pending.resolve(message.result);
          }
        } else if (message.method) {
          this.notifications.push({
            method: message.method,
            params: message.params ?? {},
          });
        }
      }
    });
    this.child.stderr.setEncoding("utf8");
    this.child.stderr.on("data", (chunk: string) => {
      this.stderr += chunk;
    });
  }

  send(method: string, params: Record<string, unknown> = {}): Promise<unknown> {
    const id = this.nextId++;
    return new Promise((resolvePromise, reject) => {
      this.pending.set(id, { resolve: resolvePromise, reject });
      this.child.stdin.write(
        `${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`,
      );
    });
  }

  close(): void {
    this.child.stdin.end();
    this.child.kill();
  }
}

function findSystemBinary(name: string): string | undefined {
  for (const dir of ["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin"]) {
    const candidate = join(dir, name);
    if (existsSync(candidate)) return candidate;
  }
  return undefined;
}

function findHeadlessShell(): string | undefined {
  const candidates = [
    join(
      homedir(),
      ".cache/hyperframes/chrome/chrome-headless-shell/mac-158.0.8127.107/chrome-headless-shell-mac-x64/chrome-headless-shell",
    ),
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  ];
  return candidates.find((candidate) => existsSync(candidate));
}

test("media-host RPC, lint and audio helpers", async () => {
  const client = new Client();
  try {
    const init = (await client.send("initialize", {
      components: {
        ffmpegPath: findSystemBinary("ffmpeg"),
        ffprobePath: findSystemBinary("ffprobe"),
      },
    })) as Record<string, unknown>;
    assert.equal(init.protocolVersion, 1);
    assert.equal(init.hyperframesVersion, "0.10.63");

    const lint = (await client.send("project.lint", {
      projectDir: join(fixtures, "projects", "render"),
    })) as Record<string, unknown>;
    assert.equal(lint.ok, true);
    assert.equal(lint.errorCount, 0);
    assert.equal(lint.warningCount, 0);

    const probe = (await client.send("audio.probe", {
      file: join(fixtures, "media", "tone.wav"),
    })) as Record<string, unknown>;
    assert.equal(probe.hasAudio, true);
    assert.ok(Number(probe.duration) > 0.9 && Number(probe.duration) < 1.1);
    assert.ok(String(probe.formatName ?? "").length > 0);
    assert.ok(Number(probe.sampleRate) > 0);
    assert.ok(Number(probe.channels) > 0);
    assert.ok(Number(probe.bitRate) > 0);
    assert.ok(String(probe.codecName ?? "").length > 0);

    const cacheDir = mkdtempSync(join(tmpdir(), "fk-waveform-"));
    const waveform = (await client.send("audio.waveform", {
      file: join(fixtures, "media", "tone.wav"),
      bins: 64,
      cacheDir,
    })) as { bins: number[]; duration: number; cachedPath: string };
    assert.equal(waveform.bins.length, 64);
    assert.ok(
      waveform.bins.some((value) => value > 0.1),
      "waveform has signal",
    );
    assert.ok(existsSync(waveform.cachedPath));
    const cached = JSON.parse(readFileSync(waveform.cachedPath, "utf8")) as {
      bins: number[];
    };
    assert.equal(cached.bins.length, 64);
    // Second call reads the cache.
    const waveform2 = (await client.send("audio.waveform", {
      file: join(fixtures, "media", "tone.wav"),
      bins: 64,
      cacheDir,
    })) as { cachedPath: string };
    assert.equal(waveform2.cachedPath, waveform.cachedPath);
    // A corrupt cache file is ignored and recomputed.
    writeFileSync(waveform.cachedPath, "{not json");
    const waveform3 = (await client.send("audio.waveform", {
      file: join(fixtures, "media", "tone.wav"),
      bins: 64,
      cacheDir,
    })) as { bins: number[]; cachedPath: string };
    assert.equal(waveform3.bins.length, 64);
    const repaired = JSON.parse(readFileSync(waveform3.cachedPath, "utf8")) as {
      bins: number[];
    };
    assert.equal(repaired.bins.length, 64);
    rmSync(cacheDir, { recursive: true, force: true });

    await assert.rejects(
      client.send("unknown.method", {}),
      (error: Error & { code?: number }) => error.code === -32601,
    );
  } finally {
    client.close();
  }
});

test("audio.probe reports an actionable error when ffprobe is missing", async () => {
  const client = new Client();
  try {
    await client.send("initialize", {
      components: { ffprobePath: "/nonexistent/framekit-ffprobe" },
    });
    await assert.rejects(
      client.send("audio.probe", {
        file: join(fixtures, "media", "tone.wav"),
      }),
      (error: Error) => {
        assert.match(error.message, /FFprobe is not installed/);
        assert.match(error.message, /Settings → Components/);
        return true;
      },
    );
  } finally {
    client.close();
  }
});

test("media-host real draft render, look frames and export", async () => {
  const chromePath = findHeadlessShell();
  if (!chromePath) {
    console.log("skipping real render test: no Chrome or headless shell found");
    return;
  }
  const cacheRoot = mkdtempSync(join(tmpdir(), "fk-media-host-"));
  const client = new Client();
  try {
    await client.send("initialize", {
      components: {
        chromePath,
        ffmpegPath: findSystemBinary("ffmpeg"),
        ffprobePath: findSystemBinary("ffprobe"),
        cacheDir: join(cacheRoot, "cache"),
        extractCacheDir: join(cacheRoot, "extract"),
      },
    });
    const sourceProject = join(fixtures, "projects", "render");
    const projectDir = join(cacheRoot, "render-audio");
    cpSync(sourceProject, projectDir, { recursive: true });
    const ffprobe = findSystemBinary("ffprobe");
    const toneWav = join(fixtures, "media", "tone.wav");
    if (ffprobe) {
      const toneProbe = probeAudio(ffprobe, toneWav);
      addMusicToProject(projectDir, toneWav, toneProbe, {
        name: "Tone Bed",
        start: 0,
        volume: 0.7,
      });
    }

    const lookDir = join(cacheRoot, "look");
    const look = (await client.send("look", {
      projectDir,
      times: [0.5, 1.5],
      outDir: lookDir,
    })) as { frames: Array<{ path: string; time: number }> };
    assert.equal(look.frames.length, 2);
    for (const frame of look.frames)
      assert.ok(existsSync(frame.path), frame.path);

    const previewOutput = join(cacheRoot, "preview-render.mp4");
    const preview = (await client.send("preview.render", {
      jobId: "preview-test",
      projectDir,
      fps: 24,
      outputPath: previewOutput,
    })) as Record<string, unknown>;
    assert.equal(preview.outputPath, previewOutput);
    assert.ok(existsSync(previewOutput));
    assert.ok(Number(preview.bytes) > 0);
    assert.ok(
      Number(preview.durationSeconds) > 1.8 &&
        Number(preview.durationSeconds) < 2.3,
    );
    assert.equal(preview.width, 640);
    assert.equal(preview.height, 360);
    assert.equal(preview.fps, 24);
    if (ffprobe) {
      const renderedProbe = (await client.send("audio.probe", {
        file: previewOutput,
      })) as { hasAudio: boolean };
      assert.equal(
        renderedProbe.hasAudio,
        true,
        "preview render includes the music clip audio stream",
      );
    }
    const progress = client.notifications.filter(
      (note) =>
        note.method === "render.progress" &&
        note.params.jobId === "preview-test",
    );
    assert.ok(progress.length > 0, "progress notifications were emitted");
    assert.ok(progress.some((note) => note.params.phase === "complete"));

    const exportOutput = join(cacheRoot, "export.mp4");
    const exported = (await client.send("export.render", {
      jobId: "export-test",
      projectDir,
      fps: 24,
      quality: "draft",
      outputPath: exportOutput,
    })) as Record<string, unknown>;
    assert.equal(exported.outputPath, exportOutput);
    assert.ok(existsSync(exportOutput));
    assert.ok(Number(exported.durationSeconds) > 1.8);
  } finally {
    client.close();
    rmSync(cacheRoot, { recursive: true, force: true });
  }
});

test("media-host reports progress from the CLI and cleans up on cancel", async () => {
  const tmp = mkdtempSync(join(tmpdir(), "fk-media-cancel-"));
  const fakeCli = join(tmp, "fake-hyperframes.mjs");
  writeFileSync(
    fakeCli,
    [
      'console.log("@hf-progress " + JSON.stringify({ code: "capture", done: 1, total: 10, pct: 10 }));',
      "setInterval(() => {}, 1000);",
      "process.on('SIGTERM', () => process.exit(143));",
    ].join("\n"),
  );
  const outputPath = join(tmp, "out.mp4");
  const client = new Client();
  try {
    await client.send("initialize", {
      components: { hyperframesCli: fakeCli },
    });
    const renderPromise = client.send("export.render", {
      jobId: "cancel-job",
      projectDir: tmp,
      fps: 24,
      quality: "draft",
      outputPath,
    });
    // Wait for the progress notification before cancelling.
    const started = Date.now();
    while (
      !client.notifications.some(
        (note) =>
          note.method === "render.progress" &&
          note.params.jobId === "cancel-job",
      )
    ) {
      if (Date.now() - started > 5000)
        throw new Error("no progress notification received");
      await new Promise((resolvePromise) => setTimeout(resolvePromise, 25));
    }
    const cancelled = (await client.send("render.cancel", {
      jobId: "cancel-job",
    })) as {
      cancelled: boolean;
    };
    assert.equal(cancelled.cancelled, true);
    await assert.rejects(
      renderPromise,
      (error: Error & { code?: number }) => error.code === -32012,
    );
    assert.equal(existsSync(outputPath), false);
    assert.equal(existsSync(`${outputPath}.part-cancel-job.mp4`), false);

    // Cancelling an unknown job is a benign no-op.
    const none = (await client.send("render.cancel", { jobId: "missing" })) as {
      cancelled: boolean;
    };
    assert.equal(none.cancelled, false);
  } finally {
    client.close();
    rmSync(tmp, { recursive: true, force: true });
  }
});

test("media-host surfaces structured errors when the CLI fails", async () => {
  const tmp = mkdtempSync(join(tmpdir(), "fk-media-fail-"));
  const fakeCli = join(tmp, "fail-hyperframes.mjs");
  writeFileSync(
    fakeCli,
    'process.stderr.write("boom from fake cli\\n"); process.exit(3);',
  );
  const client = new Client();
  try {
    await client.send("initialize", {
      components: { hyperframesCli: fakeCli },
    });
    await assert.rejects(
      client.send("project.lint", { projectDir: tmp }),
      (error: Error & { code?: number; data?: { stderrTail?: string } }) => {
        assert.equal(error.code, -32020);
        assert.match(error.data?.stderrTail ?? "", /boom from fake cli/);
        return true;
      },
    );
    assert.ok(!existsSync(join(tmp, "logs")));
  } finally {
    client.close();
    rmSync(tmp, { recursive: true, force: true });
  }
});
