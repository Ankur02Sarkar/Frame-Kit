// Live scrub preview engine: serves a HyperFrames project on localhost, drives the managed
// headless Chrome shell over CDP, and captures JPEG frames at requested composition times.
// Local-only: every request is bound to 127.0.0.1 with a random path token and Chrome is
// launched with host resolution blocked except loopback.

import { type ChildProcess, spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import {
  accessSync,
  existsSync,
  constants as fsConstants,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import {
  createServer,
  type IncomingMessage,
  type Server,
  type ServerResponse,
} from "node:http";
import { tmpdir } from "node:os";
import { extname, join, normalize, relative, resolve } from "node:path";

export const LIVE_PREVIEW_VERSION = 1;
export const DEFAULT_FRAME_QUALITY = 82;
export type LiveCaptureFormat = "png" | "jpeg";

export type LiveEngineErrorCode =
  | "component_missing"
  | "invalid_project"
  | "open_timeout"
  | "open_failed"
  | "not_open"
  | "seek_failed"
  | "frame_failed";

export class LivePreviewError extends Error {
  code: LiveEngineErrorCode;
  constructor(code: LiveEngineErrorCode, message: string) {
    super(message);
    this.name = "LivePreviewError";
    this.code = code;
  }
}

export interface LiveOpenOptions {
  chromePath: string;
  projectDir: string;
  width: number;
  height: number;
  compositionWidth?: number;
  compositionHeight?: number;
  fps?: number;
  duration?: number;
  frameDir: string;
  runtimeScript?: string;
  quality?: number;
  captureFormat?: LiveCaptureFormat;
  readyTimeoutMs?: number;
}

export interface LiveOpenInfo {
  sessionId: string;
  width: number;
  height: number;
  duration: number;
  timelineKeys: string[];
  runtimeInjected: boolean;
  playerMode: "runtime" | "timelines";
  readyMs: number;
  viewport: { width: number; height: number };
  composition: { width: number; height: number };
  subcompositions: number;
}

export interface LiveFrameInfo {
  framePath: string;
  time: number;
  presentedTime: number;
  duration: number;
  width: number;
  height: number;
  bytes: number;
  captureMs: number;
  seq: number;
}

const MIME: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".htm": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".gif": "image/gif",
  ".webp": "image/webp",
  ".avif": "image/avif",
  ".ico": "image/x-icon",
  ".mp4": "video/mp4",
  ".webm": "video/webm",
  ".mov": "video/quicktime",
  ".m4v": "video/x-m4v",
  ".wav": "audio/wav",
  ".mp3": "audio/mpeg",
  ".m4a": "audio/mp4",
  ".aac": "audio/aac",
  ".flac": "audio/flac",
  ".ogg": "audio/ogg",
  ".opus": "audio/opus",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
  ".ttf": "font/ttf",
  ".otf": "font/otf",
  ".vtt": "text/vtt; charset=utf-8",
};

const sleep = (ms: number) =>
  new Promise((resolvePromise) => setTimeout(resolvePromise, ms));

function isLoopbackHost(host: string): boolean {
  return host === "127.0.0.1" || host === "localhost" || host === "[::1]";
}

function escapeHtmlAttribute(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/"/g, "&quot;")
    .replace(/</g, "&lt;");
}

function injectRuntimeScript(html: string, runtimeUrl: string): string {
  const tag = `<script src="${escapeHtmlAttribute(runtimeUrl)}"></script>\n    <style data-framekit-live-rendering="true">html,body,*{text-rendering:geometricPrecision}</style>`;
  if (/<head[^>]*>/i.test(html)) {
    return html.replace(/<head[^>]*>/i, (head) => `${head}\n    ${tag}`);
  }
  if (/<html[^>]*>/i.test(html)) {
    return html.replace(
      /<html[^>]*>/i,
      (root) => `${root}\n  <head>${tag}</head>`,
    );
  }
  return `${tag}\n${html}`;
}

function safeRelative(root: string, candidate: string): boolean {
  const rel = relative(root, candidate);
  return (
    rel === "" ||
    (!rel.startsWith("..") && !rel.startsWith("/") && !rel.startsWith("\\"))
  );
}

function startStaticServer(
  projectDir: string,
  token: string,
  runtimeScript: string | undefined,
): Promise<{ server: Server; port: number }> {
  const root = resolve(projectDir);
  const rootReal = existsSync(root) ? resolve(projectDir) : root;
  const prefix = `/p/${token}/`;
  const server = createServer((req: IncomingMessage, res: ServerResponse) => {
    try {
      if (!isLoopbackHost((req.headers.host ?? "").split(":")[0] ?? "")) {
        res.writeHead(403, { "content-type": "text/plain" });
        res.end("Forbidden host");
        return;
      }
      if (req.method !== "GET" && req.method !== "HEAD") {
        res.writeHead(405, { "content-type": "text/plain" });
        res.end("Method not allowed");
        return;
      }
      const url = new URL(req.url ?? "/", "http://127.0.0.1");
      if (url.pathname === "/__framekit_runtime.js" && runtimeScript) {
        const body = readFileSync(runtimeScript);
        res.writeHead(200, {
          "content-type": "text/javascript; charset=utf-8",
          "cache-control": "no-store",
          "content-length": body.length,
        });
        if (req.method === "HEAD") res.end();
        else res.end(body);
        return;
      }
      if (!url.pathname.startsWith(prefix)) {
        res.writeHead(404, { "content-type": "text/plain" });
        res.end("Not found");
        return;
      }
      const rawRel = decodeURIComponent(url.pathname.slice(prefix.length));
      if (rawRel.includes("\0")) {
        res.writeHead(400, { "content-type": "text/plain" });
        res.end("Bad path");
        return;
      }
      const candidate = resolve(root, normalize(rawRel));
      if (!safeRelative(rootReal, candidate)) {
        res.writeHead(403, { "content-type": "text/plain" });
        res.end("Forbidden path");
        return;
      }
      if (!existsSync(candidate) || !statSync(candidate).isFile()) {
        res.writeHead(404, { "content-type": "text/plain" });
        res.end("Not found");
        return;
      }
      const type =
        MIME[extname(candidate).toLowerCase()] ?? "application/octet-stream";
      if (rawRel === "index.html" || rawRel === "" || rawRel === "/") {
        let html = readFileSync(candidate, "utf8");
        if (runtimeScript) {
          html = injectRuntimeScript(html, "/__framekit_runtime.js");
        } else if (/<head[^>]*>/i.test(html)) {
          html = html.replace(
            /<head[^>]*>/i,
            (head) =>
              `${head}\n    <style data-framekit-live-rendering="true">html,body,*{text-rendering:geometricPrecision}</style>`,
          );
        }
        const body = Buffer.from(html, "utf8");
        res.writeHead(200, {
          "content-type": "text/html; charset=utf-8",
          "cache-control": "no-store",
          "content-length": body.length,
        });
        if (req.method === "HEAD") res.end();
        else res.end(body);
        return;
      }
      const size = statSync(candidate).size;
      const range = req.headers.range;
      if (range && /^bytes=(\d*)-(\d*)$/.test(range.trim())) {
        const match = /^bytes=(\d*)-(\d*)$/.exec(range.trim());
        let start = match?.[1] ? Number(match[1]) : 0;
        let end = match?.[2] ? Number(match[2]) : size - 1;
        if (!match?.[1] && match?.[2]) {
          start = Math.max(0, size - Number(match[2]));
          end = size - 1;
        }
        if (
          !Number.isFinite(start) ||
          !Number.isFinite(end) ||
          start > end ||
          start >= size
        ) {
          res.writeHead(416, { "content-range": `bytes */${size}` });
          res.end();
          return;
        }
        end = Math.min(end, size - 1);
        const data = readFileSync(candidate).subarray(start, end + 1);
        res.writeHead(206, {
          "content-type": type,
          "accept-ranges": "bytes",
          "content-range": `bytes ${start}-${end}/${size}`,
          "content-length": data.length,
          "cache-control": "no-store",
        });
        if (req.method === "HEAD") res.end();
        else res.end(data);
        return;
      }
      const data = readFileSync(candidate);
      res.writeHead(200, {
        "content-type": type,
        "accept-ranges": "bytes",
        "content-length": data.length,
        "cache-control": "no-store",
      });
      if (req.method === "HEAD") res.end();
      else res.end(data);
    } catch (error) {
      res.writeHead(500, { "content-type": "text/plain" });
      res.end(String(error));
    }
  });
  return new Promise((resolvePromise, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      if (!address || typeof address === "string") {
        reject(new Error("static server did not bind a TCP port"));
        return;
      }
      resolvePromise({ server, port: address.port });
    });
  });
}

interface CdpPending {
  resolve: (value: Record<string, unknown>) => void;
  reject: (error: Error) => void;
  timer: NodeJS.Timeout;
}

class CdpClient {
  private ws: WebSocket;
  private nextId = 1;
  private pending = new Map<number, CdpPending>();
  private closed = false;
  private onClose: (() => void) | undefined;

  private constructor(ws: WebSocket, onClose?: () => void) {
    this.ws = ws;
    this.onClose = onClose;
    ws.addEventListener("message", (event: MessageEvent) => {
      let message: Record<string, unknown>;
      try {
        message = JSON.parse(String(event.data)) as Record<string, unknown>;
      } catch {
        return;
      }
      const id = typeof message.id === "number" ? message.id : null;
      if (id === null) return;
      const pending = this.pending.get(id);
      if (!pending) return;
      this.pending.delete(id);
      clearTimeout(pending.timer);
      if (message.error && typeof message.error === "object") {
        const error = message.error as Record<string, unknown>;
        pending.reject(new Error(String(error.message ?? "CDP error")));
      } else {
        pending.resolve((message.result as Record<string, unknown>) ?? {});
      }
    });
    ws.addEventListener("close", () => {
      this.closed = true;
      for (const pending of this.pending.values()) {
        clearTimeout(pending.timer);
        pending.reject(new Error("CDP connection closed"));
      }
      this.pending.clear();
      this.onClose?.();
    });
    ws.addEventListener("error", () => {
      // close handler rejects pending calls
    });
  }

  static connect(url: string, timeoutMs = 8000): Promise<CdpClient> {
    return new Promise((resolvePromise, reject) => {
      let settled = false;
      const ws = new WebSocket(url);
      const timer = setTimeout(() => {
        if (settled) return;
        settled = true;
        try {
          ws.close();
        } catch {
          // ignore
        }
        reject(new Error("timed out connecting to Chrome DevTools"));
      }, timeoutMs);
      ws.addEventListener("open", () => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        resolvePromise(new CdpClient(ws));
      });
      ws.addEventListener("error", () => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        reject(new Error("could not connect to Chrome DevTools"));
      });
    });
  }

  call(
    method: string,
    params: Record<string, unknown> = {},
    timeoutMs = 12000,
  ): Promise<Record<string, unknown>> {
    if (this.closed) return Promise.reject(new Error("CDP connection closed"));
    const id = this.nextId++;
    return new Promise((resolvePromise, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`CDP call timed out: ${method}`));
      }, timeoutMs);
      this.pending.set(id, { resolve: resolvePromise, reject, timer });
      try {
        this.ws.send(JSON.stringify({ id, method, params }));
      } catch (error) {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(error instanceof Error ? error : new Error(String(error)));
      }
    });
  }

  close(): void {
    if (this.closed) return;
    this.closed = true;
    try {
      this.ws.close();
    } catch {
      // ignore
    }
  }
}

const READY_EXPRESSION = `(() => {
  const player = window.__player;
  const keys = Object.keys(window.__timelines || {});
  const pendingImages = Array.from(document.images || []).filter((img) => !img.complete).length;
  const subcomps = Array.from(document.querySelectorAll('[data-composition-src]'));
  const subcompsPending = subcomps.filter((el) => el.children.length === 0).length;
  return JSON.stringify({
    ready: document.readyState,
    hasPlayer: !!player && typeof player.renderSeek === 'function',
    keys,
    pendingImages,
    subcomps: subcomps.length,
    subcompsPending,
  });
})()`;

const SEEK_EXPRESSION = (time: number) => `(async () => {
  const time = ${Number.isFinite(time) ? time : 0};
  const player = window.__player;
  if (player && typeof player.renderSeek === 'function') {
    await player.renderSeek(time);
  } else {
    const timelines = window.__timelines || {};
    for (const key of Object.keys(timelines)) {
      const timeline = timelines[key];
      if (timeline && typeof timeline.pause === 'function') timeline.pause();
      if (timeline && typeof timeline.time === 'function') timeline.time(time, false);
    }
  }
  await new Promise((resolve) => requestAnimationFrame(resolve));
  if (document.fonts && document.fonts.status !== 'loaded' && document.fonts.ready) { try { await document.fonts.ready; } catch {} }
  const presented = player && typeof player.getTime === 'function' ? Number(player.getTime()) : time;
  const duration = player && typeof player.getDuration === 'function' ? Number(player.getDuration()) : null;
  return JSON.stringify({ time, presented, duration });
})()`;

function parseEvaluationResult(value: unknown): Record<string, unknown> {
  const result = value as {
    result?: { value?: unknown; description?: unknown };
    exceptionDetails?: unknown;
  };
  if (result?.exceptionDetails) {
    const exception = result.exceptionDetails as {
      text?: string;
      exception?: { description?: string };
    };
    throw new Error(
      exception.exception?.description ??
        exception.text ??
        "page evaluation failed",
    );
  }
  const raw = result?.result?.value;
  if (typeof raw !== "string") {
    throw new Error("page returned no JSON result");
  }
  return JSON.parse(raw) as Record<string, unknown>;
}

export class LivePreviewSession {
  private options: LiveOpenOptions;
  private server: Server | undefined;
  private token = "";
  private chrome: ChildProcess | undefined;
  private cdp: CdpClient | undefined;
  private userDataDir: string | undefined;
  private closed = false;
  private seq = 0;
  private frames: string[] = [];
  private outputWidth = 0;
  private outputHeight = 0;
  sessionId: string;
  info: LiveOpenInfo | undefined;
  chromePid: number | undefined;

  constructor(options: LiveOpenOptions) {
    this.options = options;
    this.sessionId = `live-${Date.now().toString(36)}-${randomBytes(4).toString("hex")}`;
  }

  async open(): Promise<LiveOpenInfo> {
    const started = performance.now();
    const { chromePath, projectDir, width, height, frameDir, runtimeScript } =
      this.options;
    if (!existsSync(projectDir)) {
      throw new LivePreviewError(
        "invalid_project",
        `project folder not found: ${projectDir}`,
      );
    }
    if (!existsSync(join(projectDir, "index.html"))) {
      throw new LivePreviewError(
        "invalid_project",
        "project index.html not found",
      );
    }
    try {
      accessSync(chromePath, fsConstants.X_OK);
    } catch {
      throw new LivePreviewError(
        "component_missing",
        `Chrome headless shell is missing or not executable: ${chromePath}`,
      );
    }
    if (
      !width ||
      !height ||
      width < 64 ||
      height < 64 ||
      width > 4096 ||
      height > 4096
    ) {
      throw new LivePreviewError(
        "open_failed",
        `invalid live viewport: ${width}x${height}`,
      );
    }
    mkdirSync(frameDir, { recursive: true });
    this.token = randomBytes(12).toString("hex");
    const runtime =
      runtimeScript && existsSync(runtimeScript) ? runtimeScript : undefined;
    try {
      const { server, port } = await startStaticServer(
        projectDir,
        this.token,
        runtime,
      );
      this.server = server;
      const compositionWidth = Math.round(
        this.options.compositionWidth ?? width,
      );
      const compositionHeight = Math.round(
        this.options.compositionHeight ?? height,
      );
      if (
        compositionWidth < 64 ||
        compositionHeight < 64 ||
        compositionWidth > 4096 ||
        compositionHeight > 4096
      ) {
        throw new LivePreviewError(
          "open_failed",
          `invalid composition viewport: ${compositionWidth}x${compositionHeight}`,
        );
      }
      const scale = Math.max(
        0.05,
        Math.min(width / compositionWidth, height / compositionHeight),
      );
      this.outputWidth = Math.max(1, Math.round(compositionWidth * scale));
      this.outputHeight = Math.max(1, Math.round(compositionHeight * scale));
      this.userDataDir = mkdtempSync(join(tmpdir(), "framekit-live-"));
      const url = `http://127.0.0.1:${port}/p/${this.token}/index.html`;
      const args = [
        "--remote-debugging-port=0",
        `--user-data-dir=${this.userDataDir}`,
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-networking",
        "--disable-component-update",
        "--disable-sync",
        "--disable-extensions",
        "--disable-default-apps",
        "--no-pings",
        "--mute-audio",
        "--hide-scrollbars",
        "--force-device-scale-factor=1",
        "--disable-dev-shm-usage",
        "--disable-gpu",
        "--disable-gpu-compositing",
        "--use-gl=angle",
        "--use-angle=swiftshader",
        "--enable-unsafe-swiftshader",
        "--font-render-hinting=none",
        "--disable-lcd-text",
        "--force-color-profile=srgb",
        "--disable-background-timer-throttling",
        "--disable-backgrounding-occluded-windows",
        "--disable-renderer-backgrounding",
        "--disable-background-media-suspend",
        "--disable-breakpad",
        "--disable-hang-monitor",
        "--disable-ipc-flooding-protection",
        "--disable-popup-blocking",
        "--disable-domain-reliability",
        `--window-size=${compositionWidth},${compositionHeight}`,
        "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
        "--disable-features=Translate,MediaRouter,OptimizationHints",
        url,
      ];
      const child = spawn(chromePath, args, {
        stdio: ["ignore", "ignore", "pipe"],
        detached: process.platform !== "win32",
      });
      this.chrome = child;
      this.chromePid = child.pid;
      const stderrChunks: string[] = [];
      child.stderr?.setEncoding("utf8");
      child.stderr?.on("data", (chunk: string) => {
        stderrChunks.push(chunk);
        if (stderrChunks.length > 40) stderrChunks.shift();
      });
      let exited = false;
      child.once("exit", () => {
        exited = true;
      });
      child.once("error", () => {
        exited = true;
      });

      const wsUrl = await this.waitForDevTools(stderrChunks);
      if (exited) {
        throw new LivePreviewError(
          "open_failed",
          `Chrome exited before DevTools was ready: ${stderrChunks.join("").slice(-800)}`,
        );
      }
      this.cdp = await CdpClient.connect(wsUrl);
      await this.cdp.call("Page.enable");
      await this.cdp.call("Runtime.enable");
      await this.cdp.call("Emulation.setDeviceMetricsOverride", {
        width: compositionWidth,
        height: compositionHeight,
        deviceScaleFactor: scale,
        mobile: false,
      });
      const timeoutAt = started + (this.options.readyTimeoutMs ?? 15000);
      let ready: Record<string, unknown> = {};
      while (performance.now() < timeoutAt) {
        const evaluated = await this.cdp.call("Runtime.evaluate", {
          expression: READY_EXPRESSION,
          returnByValue: true,
        });
        ready = parseEvaluationResult(evaluated);
        const keys = Array.isArray(ready.keys) ? ready.keys : [];
        const hasPlayer = ready.hasPlayer === true;
        const subcompsPending = Number(ready.subcompsPending ?? 0);
        const imagesPending = Number(ready.pendingImages ?? 0);
        if (
          ready.ready === "complete" &&
          (hasPlayer || keys.length > 0) &&
          subcompsPending === 0 &&
          imagesPending === 0
        ) {
          break;
        }
        await sleep(60);
      }
      if (!this.cdp)
        throw new LivePreviewError(
          "open_failed",
          "CDP connection closed while opening",
        );
      const keys = Array.isArray(ready.keys) ? ready.keys.map(String) : [];
      const hasPlayer = ready.hasPlayer === true;
      if (!hasPlayer && keys.length === 0) {
        throw new LivePreviewError(
          "open_timeout",
          "composition did not expose window.__player or a __timelines registration in time",
        );
      }
      // Wait for fonts and a stable first frame.
      await this.cdp.call("Runtime.evaluate", {
        expression: `(async () => { if (document.fonts && document.fonts.ready) { try { await document.fonts.ready; } catch {} } await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))); return "ok"; })()`,
        awaitPromise: true,
        returnByValue: true,
      });
      const duration = Number(this.options.duration ?? 0);
      this.info = {
        sessionId: this.sessionId,
        width: this.outputWidth,
        height: this.outputHeight,
        duration,
        timelineKeys: keys,
        runtimeInjected: Boolean(runtime),
        playerMode: hasPlayer ? "runtime" : "timelines",
        readyMs: Math.round(performance.now() - started),
        viewport: { width: this.outputWidth, height: this.outputHeight },
        composition: { width: compositionWidth, height: compositionHeight },
        subcompositions: Number(ready.subcomps ?? 0),
      };
      return this.info;
    } catch (error) {
      await this.close();
      if (error instanceof LivePreviewError) throw error;
      throw new LivePreviewError(
        "open_failed",
        error instanceof Error ? error.message : String(error),
      );
    }
  }

  private async waitForDevTools(stderrChunks: string[]): Promise<string> {
    const started = performance.now();
    while (performance.now() - started < 12000) {
      if (this.userDataDir) {
        const portFile = join(this.userDataDir, "DevToolsActivePort");
        if (existsSync(portFile)) {
          const lines = readFileSync(portFile, "utf8").trim().split(/\r?\n/);
          const port = Number(lines[0]);
          if (Number.isFinite(port) && port > 0) {
            try {
              const list = (await (
                await fetch(`http://127.0.0.1:${port}/json/list`)
              ).json()) as Array<Record<string, unknown>>;
              const page = list.find(
                (entry) =>
                  entry.type === "page" &&
                  typeof entry.webSocketDebuggerUrl === "string",
              );
              if (page && typeof page.webSocketDebuggerUrl === "string") {
                return page.webSocketDebuggerUrl;
              }
            } catch {
              // Chrome may not have opened the HTTP endpoint yet.
            }
          }
        }
      }
      if (
        this.chrome?.exitCode !== null &&
        this.chrome?.exitCode !== undefined
      ) {
        throw new LivePreviewError(
          "open_failed",
          `Chrome exited while starting: ${stderrChunks.join("").slice(-800)}`,
        );
      }
      await sleep(40);
    }
    throw new LivePreviewError(
      "open_timeout",
      `Chrome DevTools did not start in time: ${stderrChunks.join("").slice(-800)}`,
    );
  }

  async seek(time: number): Promise<LiveFrameInfo> {
    if (!this.cdp || this.closed || !this.info) {
      throw new LivePreviewError(
        "not_open",
        "live preview session is not open",
      );
    }
    const started = performance.now();
    const requested = Number.isFinite(time) ? Math.max(0, time) : 0;
    try {
      const evaluated = await this.cdp.call("Runtime.evaluate", {
        expression: SEEK_EXPRESSION(requested),
        awaitPromise: true,
        returnByValue: true,
      });
      const result = parseEvaluationResult(evaluated);
      const format = this.options.captureFormat ?? "jpeg";
      const capture = await this.cdp.call("Page.captureScreenshot", {
        format,
        ...(format === "jpeg"
          ? { quality: this.options.quality ?? DEFAULT_FRAME_QUALITY }
          : {}),
        fromSurface: true,
        captureBeyondViewport: false,
      });
      const base64 = capture.data;
      if (typeof base64 !== "string") {
        throw new Error("Chrome returned no screenshot data");
      }
      const bytes = Buffer.from(base64, "base64");
      this.seq += 1;
      const extension = format === "jpeg" ? "jpg" : "png";
      const framePath = join(
        this.options.frameDir,
        `frame-${this.seq}.${extension}`,
      );
      const tempPath = `${framePath}.part-${process.pid}`;
      writeFileSync(tempPath, bytes);
      renameSync(tempPath, framePath);
      this.frames.push(framePath);
      while (this.frames.length > 4) {
        const old = this.frames.shift();
        if (old) {
          try {
            rmSync(old, { force: true });
          } catch {
            // ignore
          }
        }
      }
      const presentedTime =
        typeof result.presented === "number" &&
        Number.isFinite(result.presented)
          ? result.presented
          : requested;
      const duration =
        typeof result.duration === "number" && Number.isFinite(result.duration)
          ? result.duration
          : this.info.duration;
      return {
        framePath,
        time: requested,
        presentedTime,
        duration,
        width: this.info.width,
        height: this.info.height,
        bytes: bytes.length,
        captureMs: Math.round((performance.now() - started) * 10) / 10,
        seq: this.seq,
      };
    } catch (error) {
      if (error instanceof LivePreviewError) throw error;
      throw new LivePreviewError(
        "seek_failed",
        error instanceof Error ? error.message : String(error),
      );
    }
  }

  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    try {
      this.cdp?.close();
    } catch {
      // ignore
    }
    this.cdp = undefined;
    const child = this.chrome;
    this.chrome = undefined;
    if (child?.pid && child.exitCode === null) {
      try {
        if (process.platform !== "win32") process.kill(-child.pid, "SIGTERM");
        else child.kill("SIGTERM");
      } catch {
        try {
          child.kill("SIGTERM");
        } catch {
          // ignore
        }
      }
      const waitUntil = performance.now() + 800;
      while (child.exitCode === null && performance.now() < waitUntil) {
        await sleep(30);
      }
      if (child.exitCode === null) {
        try {
          if (process.platform !== "win32" && child.pid)
            process.kill(-child.pid, "SIGKILL");
          else child.kill("SIGKILL");
        } catch {
          // ignore
        }
      }
    }
    if (this.server) {
      await new Promise<void>((resolvePromise) => {
        this.server?.close(() => resolvePromise());
        // Do not wait forever for keep-alive connections.
        setTimeout(resolvePromise, 300).unref?.();
      });
    }
    this.server = undefined;
    if (this.userDataDir) {
      try {
        rmSync(this.userDataDir, {
          recursive: true,
          force: true,
          maxRetries: 3,
          retryDelay: 50,
        });
      } catch {
        // ignore cleanup race
      }
    }
    this.userDataDir = undefined;
    for (const path of this.frames.splice(0)) {
      try {
        rmSync(path, { force: true });
      } catch {
        // ignore
      }
    }
    try {
      rmSync(this.options.frameDir, { recursive: true, force: true });
    } catch {
      // ignore
    }
  }
}

export class LivePreviewEngine {
  private session: LivePreviewSession | null = null;

  get activeSession(): LivePreviewSession | null {
    return this.session;
  }

  async open(options: LiveOpenOptions): Promise<LiveOpenInfo> {
    if (this.session) {
      await this.session.close();
      this.session = null;
    }
    const session = new LivePreviewSession(options);
    try {
      const info = await session.open();
      this.session = session;
      return info;
    } catch (error) {
      await session.close();
      throw error;
    }
  }

  async seek(time: number): Promise<LiveFrameInfo> {
    if (!this.session) {
      throw new LivePreviewError("not_open", "live preview is not open");
    }
    return this.session.seek(time);
  }

  async close(): Promise<void> {
    const session = this.session;
    this.session = null;
    if (session) await session.close();
  }
}
