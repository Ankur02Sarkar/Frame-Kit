#!/usr/bin/env node
// Headless visual + accessibility QA for the Framekit marketing site.
// Starts a deterministic fixture release API and the web dev server, drives Chrome over CDP,
// checks tokens/Outfit/overflow/headings/focus/copy for every route, and writes screenshots to
// docs/snapshots/web/. Usage: node scripts/web-qa.mjs [--out <dir>] [--keep-open]
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createApp } from "../apps/api/src/index.ts";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const outDir = resolve(
  argValue("--out") ?? join(root, "docs", "snapshots", "web"),
);
const keepOpen = process.argv.includes("--keep-open");
const WEB_URL = "http://127.0.0.1:5173";

function argValue(flag) {
  const index = process.argv.indexOf(flag);
  return index >= 0 ? process.argv[index + 1] : undefined;
}

function findChrome() {
  // biome-ignore lint/suspicious/noUndeclaredEnvVars: QA script accepts an optional Chrome override
  if (process.env.FRAMEKIT_CHROME_PATH) return process.env.FRAMEKIT_CHROME_PATH;
  const home = homedir();
  const cache = join(home, ".cache/hyperframes/chrome/chrome-headless-shell");
  const candidates = [];
  for (const platform of ["mac-158.0.8127.107", "mac-arm64-158.0.8127.107"]) {
    candidates.push(
      join(
        cache,
        platform,
        "chrome-headless-shell-mac-x64/chrome-headless-shell",
      ),
      join(
        cache,
        platform,
        "chrome-headless-shell-mac-arm64/chrome-headless-shell",
      ),
    );
  }
  candidates.push(
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/usr/bin/chromium",
    "/usr/bin/google-chrome",
    "/usr/bin/google-chrome-stable",
  );
  return candidates.find((candidate) => existsSync(candidate)) ?? null;
}

function sleep(ms) {
  return new Promise((resolvePromise) => setTimeout(resolvePromise, ms));
}

async function freePort() {
  return new Promise((resolvePromise, reject) => {
    const server = createServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      const port = typeof address === "object" && address ? address.port : 0;
      server.close(() => resolvePromise(port));
    });
  });
}

const releaseFixture = {
  tag_name: "v0.2.0",
  name: "Framekit 0.2.0",
  draft: false,
  prerelease: false,
  html_url: "https://github.com/Ankur02Sarkar/Frame-Kit/releases/tag/v0.2.0",
  body: "## Highlights\n- Faster draft previews and a new live preview fallback banner\n- Typed template forms with media pickers\n- Local Kokoro voiceovers with 28 English voices\n\n### Fixes\n- Timeline drag conflicts now reload cleanly\n- Release checksums available in the manifest",
  published_at: "2026-12-20T10:00:00Z",
  created_at: "2026-12-20T09:00:00Z",
  assets: [
    ["framekit-desktop-macos-aarch64.dmg", 118_000_000],
    ["framekit-desktop-macos-x86_64.app.zip", 114_000_000],
    ["framekit-desktop-windows-x86_64.msix", 124_000_000],
    ["framekit-desktop-windows-x86_64.zip", 123_000_000],
    ["framekit-desktop-linux-x86_64.tar.gz", 134_000_000],
    ["framekit-desktop-linux-arm64.tar.gz", 130_000_000],
    ["framekit-desktop_0.2.0_amd64.deb", 135_000_000],
    ["release-manifest.json", 8_000],
  ].map(([name, size]) => ({
    name,
    size,
    browser_download_url: `https://github.com/Ankur02Sarkar/Frame-Kit/releases/download/v0.2.0/${name}`,
  })),
};

const manifestFixture = {
  schemaVersion: 1,
  tag: "v0.2.0",
  version: "0.2.0",
  artifacts: [
    {
      name: "framekit-desktop-macos-aarch64.dmg",
      sha256: "a".repeat(64),
    },
    {
      name: "framekit-desktop-windows-x86_64.msix",
      sha256: "b".repeat(64),
    },
    {
      name: "framekit-desktop-linux-x86_64.tar.gz",
      sha256: "c".repeat(64),
    },
  ],
};

let fixtureMode = "ok";

function fixtureFetch() {
  return async (input) => {
    const url =
      typeof input === "string"
        ? input
        : input instanceof URL
          ? input.toString()
          : input.url;
    if (url.endsWith("release-manifest.json")) {
      return new Response(JSON.stringify(manifestFixture), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }
    if (url.includes("/repos/")) {
      if (fixtureMode === "error") {
        return new Response("upstream unavailable", { status: 503 });
      }
      if (fixtureMode === "empty") {
        return new Response(JSON.stringify([]), {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      }
      return new Response(JSON.stringify([releaseFixture]), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }
    return new Response("not found", { status: 404 });
  };
}

async function startFixtureApi() {
  const app = createApp({
    fetch: fixtureFetch(),
    cache: null,
    repo: "Ankur02Sarkar/Frame-Kit",
  });
  const port = await freePort();
  const server = createServer(async (req, res) => {
    try {
      const headers = new Headers();
      for (const [key, value] of Object.entries(req.headers)) {
        if (Array.isArray(value)) headers.set(key, value.join(", "));
        else if (typeof value === "string") headers.set(key, value);
      }
      const request = new Request(`http://127.0.0.1:${port}${req.url ?? "/"}`, {
        method: req.method ?? "GET",
        headers,
      });
      const response = await app.fetch(request);
      const responseHeaders = {};
      response.headers.forEach((value, key) => {
        responseHeaders[key] = value;
      });
      res.writeHead(response.status, responseHeaders);
      const buffer = Buffer.from(await response.arrayBuffer());
      res.end(buffer);
    } catch (error) {
      res.writeHead(500, { "content-type": "text/plain" });
      res.end(String(error));
    }
  });
  await new Promise((resolvePromise) =>
    server.listen(port, "127.0.0.1", resolvePromise),
  );
  return { server, port };
}

async function startWebServer(apiPort) {
  const child = spawn("bun", ["run", "dev"], {
    cwd: join(root, "apps", "web"),
    env: {
      ...process.env,
      FRAMEKIT_API_ORIGIN: `http://127.0.0.1:${apiPort}`,
    },
    stdio: ["ignore", "pipe", "pipe"],
    detached: process.platform !== "win32",
  });
  let logs = "";
  child.stdout.on("data", (chunk) => {
    logs += chunk.toString();
  });
  child.stderr.on("data", (chunk) => {
    logs += chunk.toString();
  });
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline) {
    try {
      const response = await fetch(WEB_URL, {
        signal: AbortSignal.timeout(2000),
      });
      if (response.ok) return { child, logs: () => logs };
    } catch {
      // keep waiting
    }
    await sleep(500);
  }
  killProcessTree(child);
  throw new Error(`web dev server did not start in time:\n${logs}`);
}

function killProcessTree(child) {
  if (!child || child.exitCode !== null) return;
  try {
    if (process.platform !== "win32" && child.pid)
      process.kill(-child.pid, "SIGTERM");
    else child.kill("SIGTERM");
  } catch {
    try {
      child.kill("SIGTERM");
    } catch {
      // ignore
    }
  }
}

class CdpClient {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    ws.addEventListener("message", (event) => {
      let message;
      try {
        message = JSON.parse(String(event.data));
      } catch {
        return;
      }
      if (typeof message.id === "number") {
        const pending = this.pending.get(message.id);
        if (!pending) return;
        this.pending.delete(message.id);
        clearTimeout(pending.timer);
        if (message.error)
          pending.reject(new Error(message.error.message ?? "CDP error"));
        else pending.resolve(message.result ?? {});
        return;
      }
      const handlers = this.listeners.get(message.method);
      if (handlers) {
        for (const handler of [...handlers]) handler(message.params ?? {});
      }
    });
    ws.addEventListener("close", () => {
      for (const pending of this.pending.values()) {
        clearTimeout(pending.timer);
        pending.reject(new Error("CDP connection closed"));
      }
      this.pending.clear();
    });
  }

  static async connect(url) {
    const ws = new WebSocket(url);
    await new Promise((resolvePromise, reject) => {
      const timer = setTimeout(
        () => reject(new Error("CDP connect timeout")),
        8000,
      );
      ws.addEventListener("open", () => {
        clearTimeout(timer);
        resolvePromise();
      });
      ws.addEventListener("error", () => {
        clearTimeout(timer);
        reject(new Error("CDP connect failed"));
      });
    });
    return new CdpClient(ws);
  }

  call(method, params = {}, timeoutMs = 15000) {
    const id = this.nextId++;
    return new Promise((resolvePromise, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`CDP call timed out: ${method}`));
      }, timeoutMs);
      this.pending.set(id, { resolve: resolvePromise, reject, timer });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  on(method, handler) {
    if (!this.listeners.has(method)) this.listeners.set(method, new Set());
    this.listeners.get(method).add(handler);
    return () => this.listeners.get(method)?.delete(handler);
  }

  waitFor(method, timeoutMs = 15000) {
    return new Promise((resolvePromise, reject) => {
      const timer = setTimeout(() => {
        off();
        reject(new Error(`Timed out waiting for ${method}`));
      }, timeoutMs);
      const off = this.on(method, (params) => {
        clearTimeout(timer);
        off();
        resolvePromise(params);
      });
    });
  }

  close() {
    try {
      this.ws.close();
    } catch {
      // ignore
    }
  }
}

async function launchChrome(chromePath, width, height) {
  const port = await freePort();
  const profile = mkdtempSync(join(tmpdir(), "framekit-web-qa-"));
  const args = [
    chromePath.includes("chrome-headless-shell")
      ? "--headless"
      : "--headless=new",
    `--remote-debugging-port=${port}`,
    "--remote-debugging-address=127.0.0.1",
    `--user-data-dir=${profile}`,
    `--window-size=${width},${height}`,
    "--hide-scrollbars",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-gpu",
    "--disable-background-timer-throttling",
    "--autoplay-policy=no-user-gesture-required",
    "about:blank",
  ];
  const child = spawn(chromePath, args, { stdio: "ignore" });
  const deadline = Date.now() + 15_000;
  let target = null;
  while (Date.now() < deadline && !target) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`, {
        signal: AbortSignal.timeout(1000),
      });
      if (response.ok) {
        const list = await response.json();
        target = list.find(
          (item) => item.type === "page" && item.webSocketDebuggerUrl,
        );
      }
    } catch {
      // retry
    }
    if (!target) await sleep(200);
  }
  if (!target) {
    try {
      child.kill("SIGKILL");
    } catch {
      // ignore
    }
    throw new Error("Chrome did not expose a page target");
  }
  return { child, port, profile, target };
}

const BANNED_COPY_PATTERNS = [
  "hyperframes?",
  String.raw`\bphase\s+\d+[a-z]?\b`,
  String.raw`\bnext\s+phases?\b`,
  String.raw`\b(?:arrives?|arriving|coming)\s+in\s+phase\b`,
  String.raw`\brevolutionary\b`,
  String.raw`\bseamless(?:ly)?\b`,
  String.raw`\beffortless(?:ly)?\b`,
  String.raw`\bunleash\b`,
  String.raw`\bsupercharge\b`,
  String.raw`\bcutting[- ]edge\b`,
  String.raw`\bgame[- ]chang(?:er|ing)\b`,
  String.raw`\bworld[- ]class\b`,
  String.raw`\bAI[- ]powered\b`,
  "makes it real",
  "bring the agent",
  "ready when you are",
  "no mockups",
];

const routes = [
  {
    id: "home",
    path: "/",
    title: "Framekit",
    expectText: [
      "Make videos with your coding agent",
      "Preview, edit and export on your desktop",
      "Launch Promo",
      "OpenCode",
      "Kokoro",
    ],
    expectSelector: "img[src='/media/app/live-preview.png']",
  },
  {
    id: "download",
    path: "/download",
    title: "Download — Framekit",
    expectText: [
      "Framekit 0.2.0",
      "Choose another platform",
      "SHA-256",
      "GitHub release",
    ],
    expectSelector: "a[href*='/api/download/']",
    fixtureMode: "ok",
  },
  {
    id: "docs",
    path: "/docs",
    title: "Documentation — Framekit",
    expectText: [
      "How Framekit works",
      "Connect your coding agent",
      "Build from source",
    ],
    expectSelector: "#build-from-source",
  },
  {
    id: "templates",
    path: "/templates",
    title: "Templates — Framekit",
    expectText: [
      "Start from a ready-made template",
      "Launch Promo",
      "Social Reel",
      "Kinetic Title",
      "List Explainer",
    ],
    expectSelector: "video",
  },
  {
    id: "changelog",
    path: "/changelog",
    title: "Changelog — Framekit",
    expectText: ["Framekit 0.2.0", "Faster draft previews", "Assets"],
    expectSelector: "#v0\\.2\\.0",
    fixtureMode: "ok",
  },
  {
    id: "licenses",
    path: "/legal/licenses",
    title: "Third-party licenses — Framekit",
    expectText: [
      "Third-party licenses",
      "Framekit applications and bundled artifacts",
      "Rust crates",
      "HyperFrames",
    ],
    expectSelector: "section",
  },
];

const extraStates = [
  {
    id: "download-empty",
    path: "/download",
    title: "Download — Framekit",
    expectText: ["No public release yet", "Watch GitHub releases"],
    fixtureMode: "empty",
  },
  {
    id: "download-error",
    path: "/download",
    title: "Download — Framekit",
    expectText: ["load the latest release", "Retry", "GitHub releases"],
    fixtureMode: "error",
  },
  {
    id: "changelog-empty",
    path: "/changelog",
    title: "Changelog — Framekit",
    expectText: ["No releases yet", "Build from source"],
    fixtureMode: "empty",
  },
];

const results = [];
const failures = [];

async function capture(cdp, spec, theme, width, height) {
  const size = `${width}x${height}`;
  fixtureMode = spec.fixtureMode ?? "ok";
  await cdp.call("Emulation.setDeviceMetricsOverride", {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: width < 500,
  });
  const script = await cdp.call("Page.addScriptToEvaluateOnNewDocument", {
    source: `try { localStorage.setItem("framekit-theme", ${JSON.stringify(theme)}); } catch (e) {}`,
  });
  const loadPromise = cdp.waitFor("Page.loadEventFired");
  await cdp.call("Page.navigate", { url: `${WEB_URL}${spec.path}` });
  await loadPromise;
  try {
    await cdp.call("Page.removeScriptToEvaluateOnNewDocument", {
      identifier: script.identifier,
    });
  } catch {
    // Headless Chrome may drop injected scripts across navigations; theme selection still applied.
  }
  await cdp.call("Runtime.evaluate", {
    expression: `document.fonts.ready.then(() => new Promise((resolve) => setTimeout(resolve, 450)))`,
    awaitPromise: true,
  });
  // Scroll through the page so lazy images load, wait for them, then return to the top for the shot.
  await cdp.call("Runtime.evaluate", {
    awaitPromise: true,
    expression: `(async () => {
      const root = document.documentElement;
      const previousBehavior = root.style.scrollBehavior;
      root.style.scrollBehavior = "auto";
      const total = Math.max(root.scrollHeight, document.body.scrollHeight);
      for (let y = 0; y < total; y += Math.max(400, window.innerHeight * 0.8)) {
        window.scrollTo(0, y);
        await new Promise((resolve) => setTimeout(resolve, 70));
      }
      window.scrollTo(0, total);
      await new Promise((resolve) => setTimeout(resolve, 150));
      await Promise.all([...document.images].map((img) => img.complete ? null : new Promise((resolve) => {
        img.addEventListener("load", resolve, { once: true });
        img.addEventListener("error", resolve, { once: true });
        setTimeout(resolve, 2500);
      })));
      window.scrollTo({ top: 0, left: 0, behavior: "instant" });
      root.style.scrollBehavior = previousBehavior;
      await new Promise((resolve) => setTimeout(resolve, 250));
      window.scrollTo({ top: 0, left: 0, behavior: "instant" });
    })()`,
  });

  const evalResult = await cdp.call("Runtime.evaluate", {
    returnByValue: true,
    expression: `(() => {
      const html = document.documentElement;
      const body = document.body;
      const h1s = [...document.querySelectorAll("h1")];
      const bodyFont = getComputedStyle(body).fontFamily;
      const h1Font = h1s[0] ? getComputedStyle(h1s[0]).fontFamily : "";
      const expected = ${JSON.stringify(spec.expectText ?? [])};
      const text = body.textContent || "";
      const missing = expected.filter((value) => !text.includes(value));
      const bannedPatterns = ${JSON.stringify(spec.id === "licenses" ? [] : BANNED_COPY_PATTERNS)};
      const bannedCopy = bannedPatterns
        .map((pattern) => ({ pattern, source: new RegExp(pattern, "i") }))
        .filter(({ source }) => source.test(text))
        .map(({ pattern }) => pattern);
      const imgs = [...document.images].filter((img) => {
        const rect = img.getBoundingClientRect();
        return rect.width > 0 && rect.height > 0;
      });
      const brokenImages = imgs.filter((img) => !img.complete || img.naturalWidth === 0).map((img) => img.src);
      const selector = ${JSON.stringify(spec.expectSelector ?? "")};
      const selectorPresent = selector ? Boolean(document.querySelector(selector)) : true;
      const interactive = document.querySelectorAll("a[href], button:not([disabled])").length;
      const emptyLinks = [...document.querySelectorAll("a[href]")].filter((a) => !a.getAttribute("href") || a.getAttribute("href") === "#").length;
      return {
        title: document.title,
        h1Count: h1s.length,
        h1Text: h1s[0]?.innerText?.trim() ?? "",
        bodyFont,
        h1Font,
        missing,
        bannedCopy,
        overflow: Math.max(html.scrollWidth, body.scrollWidth) - window.innerWidth,
        brokenImages,
        selectorPresent,
        interactive,
        emptyLinks,
        theme: document.documentElement.dataset.theme,
        darkClass: document.documentElement.classList.contains("dark"),
        bodyBg: getComputedStyle(body).backgroundColor,
        bodyColor: getComputedStyle(body).color,
        scrollHeight: Math.max(html.scrollHeight, body.scrollHeight),
      };
    })()`,
  });
  const info = evalResult.result.value;

  const shot = await cdp.call("Page.captureScreenshot", {
    format: "png",
    fromSurface: true,
    captureBeyondViewport: false,
  });
  const fileName = `${spec.id}-${theme}-${size}.png`;
  mkdirSync(outDir, { recursive: true });
  writeFileSync(join(outDir, fileName), Buffer.from(shot.data, "base64"));

  // Keyboard focus sanity: Tab should move focus to an interactive element.
  await cdp.call("Runtime.evaluate", {
    expression: "document.body.focus({ preventScroll: true })",
  });
  await cdp.call("Input.dispatchKeyEvent", {
    type: "keyDown",
    key: "Tab",
    code: "Tab",
    windowsVirtualKeyCode: 9,
    nativeVirtualKeyCode: 9,
  });
  await cdp.call("Input.dispatchKeyEvent", {
    type: "keyUp",
    key: "Tab",
    code: "Tab",
    windowsVirtualKeyCode: 9,
    nativeVirtualKeyCode: 9,
  });
  const focusResult = await cdp.call("Runtime.evaluate", {
    returnByValue: true,
    expression: `(() => {
      const el = document.activeElement;
      if (!el || el === document.body || el === document.documentElement) return { ok: false, tag: el?.tagName ?? "none" };
      const style = getComputedStyle(el);
      return { ok: true, tag: el.tagName, text: (el.innerText || el.getAttribute("aria-label") || "").trim().slice(0, 60), outline: style.outlineStyle };
    })()`,
  });
  const focus = focusResult.result.value;

  const check = {
    route: spec.id,
    path: spec.path,
    theme,
    size,
    screenshot: fileName,
    ...info,
    focus,
    passed: true,
    problems: [],
  };
  if (info.title !== spec.title)
    check.problems.push(`title expected ${spec.title}, got ${info.title}`);
  if (info.h1Count !== 1)
    check.problems.push(`expected exactly one h1, got ${info.h1Count}`);
  if (!/Outfit/i.test(info.bodyFont))
    check.problems.push(`body font is ${info.bodyFont}, expected Outfit`);
  if (info.h1Font && !/Outfit/i.test(info.h1Font))
    check.problems.push(`h1 font is ${info.h1Font}, expected Outfit`);
  if (info.missing.length > 0)
    check.problems.push(`missing text: ${info.missing.join(" | ")}`);
  if (info.bannedCopy.length > 0)
    check.problems.push(`banned copy: ${info.bannedCopy.join(" | ")}`);
  if (info.overflow > 1)
    check.problems.push(`horizontal overflow: ${info.overflow}px`);
  if (info.brokenImages.length > 0)
    check.problems.push(`broken images: ${info.brokenImages.join(", ")}`);
  if (!info.selectorPresent)
    check.problems.push(`missing selector ${spec.expectSelector}`);
  if (info.interactive < 3)
    check.problems.push(`too few interactive elements: ${info.interactive}`);
  if (info.emptyLinks > 0)
    check.problems.push(`empty/hash links: ${info.emptyLinks}`);
  if (info.theme !== theme)
    check.problems.push(`theme expected ${theme}, got ${info.theme}`);
  if (info.darkClass !== (theme === "dark"))
    check.problems.push("dark class mismatch");
  if (!focus.ok) check.problems.push(`Tab focus landed on ${focus.tag}`);
  check.passed = check.problems.length === 0;
  results.push(check);
  if (!check.passed) {
    failures.push(`${spec.id} ${theme} ${size}: ${check.problems.join("; ")}`);
  }
}

async function main() {
  const chromePath = findChrome();
  if (!chromePath) {
    throw new Error(
      "No Chrome/Chrome headless shell found; set FRAMEKIT_CHROME_PATH.",
    );
  }
  console.log(`web QA using ${chromePath}`);
  const fixture = await startFixtureApi();
  const web = await startWebServer(fixture.port);
  const chrome = await launchChrome(chromePath, 1440, 900);
  const cdp = await CdpClient.connect(chrome.target.webSocketDebuggerUrl);
  try {
    await cdp.call("Page.enable");
    await cdp.call("Runtime.enable");

    for (const theme of ["dark", "light"]) {
      for (const [width, height] of [
        [1440, 900],
        [390, 844],
      ]) {
        for (const route of routes) {
          fixtureMode = route.fixtureMode ?? "ok";
          await capture(cdp, route, theme, width, height);
          console.log(`captured ${route.id} ${theme} ${width}x${height}`);
        }
        for (const state of extraStates) {
          fixtureMode = state.fixtureMode ?? "ok";
          await capture(cdp, state, theme, width, height);
          console.log(`captured ${state.id} ${theme} ${width}x${height}`);
        }
      }
    }
  } finally {
    cdp.close();
    if (!keepOpen) {
      try {
        chrome.child.kill("SIGTERM");
      } catch {
        // ignore
      }
      killProcessTree(web.child);
      fixture.server.close();
    }
  }

  mkdirSync(outDir, { recursive: true });
  writeFileSync(
    join(outDir, "qa-report.json"),
    `${JSON.stringify(
      {
        schemaVersion: 1,
        generatedAt: new Date().toISOString(),
        baseUrl: WEB_URL,
        screenshotCount: results.length,
        passed: failures.length === 0,
        failures,
        results,
      },
      null,
      2,
    )}\n`,
  );
  if (failures.length > 0) {
    console.error(`web QA failed (${failures.length}):`);
    for (const failure of failures) console.error(` - ${failure}`);
    process.exit(1);
  }
  console.log(`web QA passed: ${results.length} captures written to ${outDir}`);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
