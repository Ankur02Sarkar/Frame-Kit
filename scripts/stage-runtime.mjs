#!/usr/bin/env node
// Stages the Node 24 runtime, compiled runtime dist and hoisted production node_modules
// for a target bundle. Usage:
//   node scripts/stage-runtime.mjs [--target macos-x64] [--out target/bundle-runtime/<target>]
//                                  [--skip-node-download --node <path>] [--force]
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  chmodSync,
  cpSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const nodeManifest = JSON.parse(
  readFileSync(join(root, "packaging/node-runtime.json"), "utf8"),
);
const runtimeDir = join(root, "services/runtime");
const runtimePkg = JSON.parse(
  readFileSync(join(runtimeDir, "package.json"), "utf8"),
);

function args() {
  const argv = process.argv.slice(2);
  const out = {
    target: null,
    outDir: null,
    skipNodeDownload: false,
    node: null,
    force: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--target") out.target = argv[++i];
    else if (arg.startsWith("--target=")) out.target = arg.slice(9);
    else if (arg === "--out") out.outDir = argv[++i];
    else if (arg.startsWith("--out=")) out.outDir = arg.slice(6);
    else if (arg === "--node") out.node = argv[++i];
    else if (arg.startsWith("--node=")) out.node = arg.slice(7);
    else if (arg === "--skip-node-download") out.skipNodeDownload = true;
    else if (arg === "--force") out.force = true;
  }
  return out;
}

function hostTarget() {
  const os = process.platform === "darwin" ? "macos" : process.platform;
  const arch = process.arch === "arm64" ? "arm64" : "x64";
  return `${os}-${arch}`;
}

function sha256(path) {
  const hash = createHash("sha256");
  hash.update(readFileSync(path));
  return hash.digest("hex");
}

async function download(url, dest) {
  if (existsSync(dest)) return;
  mkdirSync(dirname(dest), { recursive: true });
  const response = await fetch(url);
  if (!response.ok)
    throw new Error(`download failed ${response.status}: ${url}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  const temp = `${dest}.part-${process.pid}`;
  writeFileSync(temp, bytes);
  cpSync(temp, dest);
  rmSync(temp, { force: true });
}

function extract(archive, dest) {
  mkdirSync(dest, { recursive: true });
  execFileSync("tar", ["-xf", archive, "-C", dest], { stdio: "inherit" });
}

function run(cmd, argv, opts) {
  execFileSync(cmd, argv, { stdio: "inherit", ...opts });
}

async function main() {
  const opts = args();
  const target = opts.target ?? hostTarget();
  const spec = nodeManifest.targets[target];
  if (!spec) {
    console.error(
      `unknown target '${target}'; expected one of ${Object.keys(nodeManifest.targets).join(", ")}`,
    );
    process.exit(2);
  }
  const outDir = resolve(
    opts.outDir ?? join(root, "target", "bundle-runtime", target),
  );
  if (opts.force) rmSync(outDir, { recursive: true, force: true });
  if (existsSync(join(outDir, ".staged")) && !opts.force) {
    console.log(`runtime stage already exists: ${outDir}`);
    return;
  }
  mkdirSync(outDir, { recursive: true });

  console.log(`staging runtime for ${target} → ${outDir}`);
  // 1. Build TypeScript runtime (requires Bun; tsc emits dist/*.js).
  console.log("building services/runtime dist…");
  run("bun", ["run", "build"], { cwd: runtimeDir });
  rmSync(join(outDir, "dist"), { recursive: true, force: true });
  cpSync(join(runtimeDir, "dist"), join(outDir, "dist"), { recursive: true });
  if (!existsSync(join(outDir, "dist", "media-host.js"))) {
    throw new Error("runtime dist missing media-host.js after build");
  }

  // 2. Node binary.
  const nodeDir = join(outDir, "node");
  mkdirSync(nodeDir, { recursive: true });
  const nodeName = spec.binary;
  const nodeDest = join(nodeDir, nodeName);
  if (opts.node) {
    cpSync(resolve(opts.node), nodeDest);
  } else if (opts.skipNodeDownload) {
    throw new Error("--skip-node-download requires --node <path>");
  } else {
    const cacheDir = join(root, "target", "runtime-cache");
    const archive = join(cacheDir, spec.archive.split("/").pop());
    console.log(
      `fetching Node ${nodeManifest.version} (${spec.archive.split("/").pop()})…`,
    );
    await download(spec.archive, archive);
    const actual = sha256(archive);
    if (actual !== spec.sha256) {
      throw new Error(
        `Node archive checksum mismatch: expected ${spec.sha256}, got ${actual}`,
      );
    }
    const extractDir = join(
      cacheDir,
      `extract-${target}-${nodeManifest.version}`,
    );
    if (!existsSync(join(extractDir, spec.node))) {
      rmSync(extractDir, { recursive: true, force: true });
      extract(archive, extractDir);
    }
    cpSync(join(extractDir, spec.node), nodeDest);
  }
  if (process.platform !== "win32") chmodSync(nodeDest, 0o755);

  // 3. Hoisted production node_modules in an isolated package (no Bun symlink farm).
  const stagePkg = JSON.parse(JSON.stringify(runtimePkg));
  delete stagePkg.devDependencies;
  delete stagePkg.scripts;
  stagePkg.version = runtimePkg.version;
  const installDir = join(outDir, ".install");
  rmSync(installDir, { recursive: true, force: true });
  mkdirSync(installDir, { recursive: true });
  writeFileSync(
    join(installDir, "package.json"),
    `${JSON.stringify(stagePkg, null, 2)}\n`,
  );
  cpSync(join(root, "patches"), join(installDir, "patches"), {
    recursive: true,
  });
  const rootPkg = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
  if (rootPkg.patchedDependencies) {
    const patched = JSON.parse(
      readFileSync(join(installDir, "package.json"), "utf8"),
    );
    patched.patchedDependencies = rootPkg.patchedDependencies;
    writeFileSync(
      join(installDir, "package.json"),
      `${JSON.stringify(patched, null, 2)}\n`,
    );
  }
  // Use the checked-in lockfile from the repo? The isolated package has no lock; exact pins
  // are frozen by the workspace lock and re-resolved deterministically from exact versions.
  console.log("installing production runtime dependencies…");
  run("bun", ["install", "--production", "--linker=hoisted", "--no-save"], {
    cwd: installDir,
    env: {
      ...process.env,
      // Keep Bun's package cache outside target/ so cargo caches cannot restore a stale
      // install tree into the isolated stage.
      BUN_INSTALL_CACHE_DIR: join(tmpdir(), "framekit-bun-cache"),
    },
  });
  rmSync(join(outDir, "node_modules"), { recursive: true, force: true });
  cpSync(join(installDir, "node_modules"), join(outDir, "node_modules"), {
    recursive: true,
    dereference: true,
  });
  rmSync(installDir, { recursive: true, force: true });
  // Rune's bundler rejects symlinks in bundled resources; some package managers emit
  // node_modules/.bin links even when copied with dereference.
  removeSymlinks(join(outDir, "node_modules"));
  pruneRuntimeModules(outDir, target);
  for (const rel of [
    "dist/media-host.js",
    "dist/agent-host.js",
    "dist/tts-host.js",
    "node_modules/kokoro-js/package.json",
    "node_modules/hyperframes/package.json",
  ]) {
    if (!existsSync(join(outDir, rel))) {
      throw new Error(`staged runtime is missing required file: ${rel}`);
    }
  }

  // 4. CLI entry and package metadata.
  mkdirSync(join(outDir, "bin"), { recursive: true });
  cpSync(
    join(runtimeDir, "bin", "framekit.mjs"),
    join(outDir, "bin", "framekit.mjs"),
  );
  chmodSync(join(outDir, "bin", "framekit.mjs"), 0o755);
  writeFileSync(
    join(outDir, "package.json"),
    `${JSON.stringify(
      {
        name: "@framekit/runtime",
        version: runtimePkg.version,
        private: true,
        type: "module",
        bin: { framekit: "./bin/framekit.mjs" },
      },
      null,
      2,
    )}\n`,
  );

  // 5. Verify the staged runtime with the bundled Node.
  const version = execFileSync(nodeDest, ["--version"], {
    encoding: "utf8",
  }).trim();
  if (!version.startsWith("v24."))
    throw new Error(`unexpected staged Node version: ${version}`);
  const tempHome = join(outDir, ".verify-home");
  rmSync(tempHome, { recursive: true, force: true });
  mkdirSync(tempHome, { recursive: true });
  const skillOut = execFileSync(
    nodeDest,
    [join(outDir, "bin", "framekit.mjs"), "skill", "list", "--json"],
    {
      encoding: "utf8",
      env: {
        ...process.env,
        FRAMEKIT_HOME: tempHome,
        FRAMEKIT_APP_RESOURCES: join(root, "apps/desktop/resources"),
      },
    },
  );
  const parsed = JSON.parse(skillOut);
  if (!parsed.ok || parsed.count < 5) {
    throw new Error(`staged CLI smoke failed: ${skillOut.slice(0, 400)}`);
  }
  rmSync(tempHome, { recursive: true, force: true });
  writeFileSync(join(outDir, ".staged"), `${nodeManifest.version}\n`);
  const size = dirSize(outDir);
  console.log(
    `runtime staged: ${outDir} (${(size / 1024 / 1024).toFixed(1)} MB)`,
  );
}

function dirSize(path) {
  if (!existsSync(path)) return 0;
  const stat = statSync(path);
  if (!stat.isDirectory()) return stat.size;
  let total = 0;
  for (const entry of readdirSafe(path)) total += dirSize(join(path, entry));
  return total;
}

function readdirSafe(path) {
  try {
    return readdirSync(path);
  } catch {
    return [];
  }
}

if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  await main();
}

/** Removes symlinks (such as node_modules/.bin entries) recursively. */
function removeSymlinks(dir) {
  if (!existsSync(dir)) return;
  for (const entry of readdirSync(dir)) {
    const child = join(dir, entry);
    const stat = lstatSync(child);
    if (stat.isSymbolicLink()) {
      rmSync(child, { force: true });
    } else if (stat.isDirectory()) {
      removeSymlinks(child);
    }
  }
}

/** Removes other-OS native binaries and bundled harness SDK binaries not needed at runtime. */
function pruneRuntimeModules(outDir, target) {
  const modules = join(outDir, "node_modules");
  const [osName, arch] = target.split("-");
  const ortOs =
    osName === "windows" ? "win32" : osName === "macos" ? "darwin" : "linux";
  // The ACP adapters use the user's installed harness; never ship the adapters' optional
  // harness SDK platform binaries.
  for (const scope of ["@anthropic-ai", "@openai"]) {
    const scopeDir = join(modules, scope);
    if (!existsSync(scopeDir)) continue;
    for (const entry of readdirSync(scopeDir)) {
      if (entry.startsWith("claude-agent-sdk-") || entry.startsWith("codex-")) {
        rmSync(join(scopeDir, entry), { recursive: true, force: true });
      }
    }
  }
  // ONNX Runtime Node ships binaries for every platform; keep only the target.
  const ortBin = join(modules, "onnxruntime-node", "bin", "napi-v3");
  if (existsSync(ortBin)) {
    for (const entry of readdirSync(ortBin)) {
      if (entry !== ortOs)
        rmSync(join(ortBin, entry), { recursive: true, force: true });
    }
    const osBin = join(ortBin, ortOs);
    if (existsSync(osBin)) {
      for (const entry of readdirSync(osBin)) {
        if (entry !== arch)
          rmSync(join(osBin, entry), { recursive: true, force: true });
      }
    }
  }
  // Browser-only ONNX build is not used by Node sidecars.
  rmSync(join(modules, "onnxruntime-web"), { recursive: true, force: true });
}
