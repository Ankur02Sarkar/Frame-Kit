// Offline project audio helpers for the `framekit` CLI: ffprobe metadata, music import and a
// minimal root-level <audio> patcher kept in lockstep with the Rust core through shared HTML
// golden fixtures.

import { spawnSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { basename, dirname, extname, join } from "node:path";

export const MUSIC_DIR = "assets/music";
export const AUDIO_LIBRARY_FILE = ".framekit/audio.json";
export const MAX_MUSIC_BYTES = 50 * 1024 * 1024;
export const SUPPORTED_AUDIO_EXTENSIONS = [
  "mp3",
  "m4a",
  "aac",
  "wav",
  "flac",
  "ogg",
];
export const MIN_CLIP_SECONDS = 0.1;

export interface AudioProbe {
  duration: number;
  formatName: string;
  codecName: string;
  sampleRate: number;
  channels: number;
  bitRate: number;
  hasAudio: boolean;
}

export interface AudioEntry {
  id: string;
  file: string;
  title: string;
  originalName: string;
  bytes: number;
  sha256: string;
  format: string;
  durationSeconds?: number | null;
  sampleRate?: number | null;
  channels?: number | null;
  bitRate?: number | null;
  codecName?: string | null;
  formatName?: string | null;
  origin: string;
  license?: string | null;
  source?: string | null;
  createdAt: string;
}

export interface AudioLibrary {
  schemaVersion: number;
  entries: AudioEntry[];
}

export function sha256Hex(bytes: Buffer | string): string {
  return createHash("sha256").update(bytes).digest("hex");
}

export class ProbeUnavailableError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ProbeUnavailableError";
  }
}

export function probeAudio(ffprobePath: string, file: string): AudioProbe {
  const result = spawnSync(
    ffprobePath,
    [
      "-v",
      "error",
      "-show_entries",
      "format=duration,size,format_name,bit_rate:stream=index,codec_type,codec_name,width,height,avg_frame_rate,sample_rate,channels,channel_layout,bit_rate",
      "-of",
      "json",
      file,
    ],
    { encoding: "utf8", maxBuffer: 8 * 1024 * 1024 },
  );
  if (result.error || result.status !== 0) {
    const stderr = (result.stderr ?? "").trim();
    if (result.error) {
      throw new ProbeUnavailableError(
        `could not run ffprobe (${ffprobePath}): ${result.error.message}. Install the video engine in Framekit → Settings → Components.`,
      );
    }
    throw new Error(
      `ffprobe could not read the audio file: ${stderr || "unknown error"}`,
    );
  }
  let parsed: {
    format?: {
      duration?: string;
      size?: string;
      format_name?: string;
      bit_rate?: string;
    };
    streams?: Array<Record<string, unknown>>;
  };
  try {
    parsed = JSON.parse(result.stdout) as typeof parsed;
  } catch {
    parsed = {};
  }
  const streams = parsed.streams ?? [];
  const audio = streams.find((stream) => stream.codec_type === "audio");
  const duration = Number(parsed.format?.duration ?? 0);
  const sampleRate = Number(audio?.sample_rate ?? 0);
  const channels = Number(audio?.channels ?? 0);
  const streamBitRate = Number(audio?.bit_rate ?? 0);
  const formatBitRate = Number(parsed.format?.bit_rate ?? 0);
  return {
    duration: Number.isFinite(duration) ? duration : 0,
    formatName:
      typeof parsed.format?.format_name === "string"
        ? parsed.format.format_name
        : "",
    codecName: typeof audio?.codec_name === "string" ? audio.codec_name : "",
    sampleRate: Number.isFinite(sampleRate) ? sampleRate : 0,
    channels: Number.isFinite(channels) ? channels : 0,
    bitRate:
      Number.isFinite(streamBitRate) && streamBitRate > 0
        ? streamBitRate
        : Number.isFinite(formatBitRate) && formatBitRate > 0
          ? formatBitRate
          : 0,
    hasAudio: Boolean(audio),
  };
}

function sanitizeStem(name: string): string {
  const ext = extname(name);
  const stem = ext ? name.slice(0, -ext.length) : name;
  let out = "";
  let lastDash = false;
  for (const ch of stem) {
    if (/[A-Za-z0-9]/.test(ch)) {
      out += ch.toLowerCase();
      lastDash = false;
    } else if (!lastDash && out.length > 0) {
      out += "-";
      lastDash = true;
    }
    if (out.length >= 40) break;
  }
  out = out.replace(/^-+|-+$/g, "");
  return out || "music";
}

function stemTitle(name: string): string {
  const ext = extname(name);
  const stem = (ext ? name.slice(0, -ext.length) : name).trim();
  return (stem || "Music").slice(0, 80);
}

function atomicWrite(path: string, bytes: Buffer | string): void {
  mkdirSync(dirname(path), { recursive: true });
  const temp = join(
    dirname(path),
    `.${basename(path)}.tmp-${process.pid}-${Math.floor(Math.random() * 1e9)}`,
  );
  writeFileSync(temp, bytes);
  renameSync(temp, path);
}

export function loadLibrary(projectDir: string): AudioLibrary {
  const path = join(projectDir, AUDIO_LIBRARY_FILE);
  let library: AudioLibrary = { schemaVersion: 1, entries: [] };
  if (existsSync(path)) {
    try {
      const parsed = JSON.parse(readFileSync(path, "utf8")) as AudioLibrary;
      if (Array.isArray(parsed.entries)) library = parsed;
    } catch {
      // corrupted metadata is rebuilt from disk
    }
  }
  library.schemaVersion = 1;
  const dir = join(projectDir, MUSIC_DIR);
  const known = new Set(library.entries.map((entry) => entry.file));
  if (existsSync(dir)) {
    for (const name of readdirSync(dir).sort()) {
      const path = join(dir, name);
      try {
        if (!statSync(path).isFile()) continue;
      } catch {
        continue;
      }
      const ext = extname(name).slice(1).toLowerCase();
      if (!SUPPORTED_AUDIO_EXTENSIONS.includes(ext)) continue;
      const relative = `${MUSIC_DIR}/${name}`;
      if (known.has(relative)) continue;
      const bytes = readFileSync(path);
      library.entries.push({
        id: randomUUID().replace(/-/g, "").slice(0, 8),
        file: relative,
        title: stemTitle(name),
        originalName: name,
        bytes: bytes.length,
        sha256: sha256Hex(bytes),
        format: ext,
        origin: "agent",
        createdAt: new Date().toISOString(),
      });
      known.add(relative);
    }
  }
  return library;
}

export function saveLibrary(projectDir: string, library: AudioLibrary): void {
  atomicWrite(
    join(projectDir, AUDIO_LIBRARY_FILE),
    `${JSON.stringify(library, null, 2)}\n`,
  );
}

function sniffAudio(ext: string, bytes: Buffer): void {
  const fail = (message: string): never => {
    throw new Error(message);
  };
  switch (ext) {
    case "wav":
      if (
        bytes.length < 12 ||
        bytes.toString("latin1", 0, 4) !== "RIFF" ||
        bytes.toString("latin1", 8, 12) !== "WAVE"
      )
        fail("file is not a valid WAV container");
      break;
    case "mp3":
      if (
        !(
          bytes.toString("latin1", 0, 3) === "ID3" ||
          (bytes.length >= 2 && bytes[0] === 0xff && (bytes[1] & 0xe0) === 0xe0)
        )
      )
        fail("file does not look like valid mp3 audio");
      break;
    case "m4a":
      if (bytes.length < 8 || bytes.toString("latin1", 4, 8) !== "ftyp")
        fail("file does not look like valid m4a audio");
      break;
    case "aac":
      if (
        !(
          (bytes.length >= 2 &&
            bytes[0] === 0xff &&
            (bytes[1] & 0xf0) === 0xf0) ||
          (bytes.length >= 8 && bytes.toString("latin1", 4, 8) === "ftyp")
        )
      )
        fail("file does not look like valid aac audio");
      break;
    case "flac":
      if (bytes.toString("latin1", 0, 4) !== "fLaC")
        fail("file is not a valid FLAC container");
      break;
    case "ogg":
      if (bytes.toString("latin1", 0, 4) !== "OggS")
        fail("file is not a valid Ogg container");
      break;
    default:
      fail(`unsupported audio format .${ext}`);
  }
}

export interface ImportedMusic {
  entry: AudioEntry;
  reused: boolean;
}

export function importMusicFile(
  projectDir: string,
  source: string,
  probe: AudioProbe,
  title?: string,
): ImportedMusic {
  const ext = extname(source).slice(1).toLowerCase();
  if (!SUPPORTED_AUDIO_EXTENSIONS.includes(ext)) {
    throw new Error(
      `unsupported audio format '.${ext}'. Supported formats: ${SUPPORTED_AUDIO_EXTENSIONS.join(", ")}`,
    );
  }
  let size = 0;
  try {
    const stat = statSync(source);
    if (!stat.isFile()) throw new Error("not a file");
    size = stat.size;
  } catch {
    throw new Error(`could not read audio file: ${source}`);
  }
  if (size === 0) throw new Error("audio file is empty");
  if (size > MAX_MUSIC_BYTES)
    throw new Error("audio file is too large (maximum 50 MB)");
  const bytes = readFileSync(source);
  sniffAudio(ext, bytes);
  const sha = sha256Hex(bytes);
  const library = loadLibrary(projectDir);
  const existing = library.entries.find(
    (entry) => entry.sha256 === sha && existsSync(join(projectDir, entry.file)),
  );
  if (existing) return { entry: existing, reused: true };
  const dir = join(projectDir, MUSIC_DIR);
  mkdirSync(dir, { recursive: true });
  const stem = sanitizeStem(basename(source));
  let fileName = `${stem}.${ext}`;
  let suffix = 2;
  while (existsSync(join(dir, fileName))) {
    fileName = `${stem}-${suffix}.${ext}`;
    suffix += 1;
    if (suffix > 999) throw new Error("could not find a free music file name");
  }
  const dest = join(dir, fileName);
  atomicWrite(dest, bytes);
  const entry: AudioEntry = {
    id: randomUUID().replace(/-/g, "").slice(0, 8),
    file: `${MUSIC_DIR}/${fileName}`,
    title: (title?.trim() || stemTitle(fileName)).slice(0, 80),
    originalName: basename(source),
    bytes: bytes.length,
    sha256: sha,
    format: ext,
    durationSeconds: probe.duration > 0 ? probe.duration : null,
    sampleRate: probe.sampleRate > 0 ? probe.sampleRate : null,
    channels: probe.channels > 0 ? probe.channels : null,
    bitRate: probe.bitRate > 0 ? probe.bitRate : null,
    codecName: probe.codecName || null,
    formatName: probe.formatName || null,
    origin: "imported",
    license: null,
    source: null,
    createdAt: new Date().toISOString(),
  };
  library.entries.push(entry);
  try {
    saveLibrary(projectDir, library);
  } catch (error) {
    rmSync(dest, { force: true });
    throw error;
  }
  return { entry, reused: false };
}

// ---------------------------------------------------------------------------
// Root audio clip insertion (shared contract with crates/framekit-core audio_clip.rs)
// ---------------------------------------------------------------------------

export interface AudioClipSpec {
  id: string;
  src: string;
  start: number;
  duration: number;
  mediaStart?: number;
  trackIndex: number;
  volume: number;
  name?: string | null;
  muted?: boolean;
}

export interface TimelineAudioClip {
  id: string;
  src: string;
  start: number;
  duration: number;
  trackIndex: number;
}

export function formatSeconds(value: number): string {
  const rounded = Math.round(Math.max(0, value) * 1000) / 1000;
  if (Math.abs(rounded - Math.round(rounded)) < 1e-9)
    return String(Math.round(rounded));
  return rounded.toFixed(3).replace(/0+$/, "").replace(/\.$/, "");
}

function attrEscape(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function findTagEnd(html: string, start: number): number | null {
  let quote: string | null = null;
  for (let index = start; index < html.length; index += 1) {
    const ch = html[index];
    if (quote) {
      if (ch === quote) quote = null;
    } else if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === ">") {
      return index + 1;
    }
  }
  return null;
}

function tagName(tag: string): string {
  return (
    tag
      .slice(1)
      .replace(/^\//, "")
      .match(/^[A-Za-z0-9-]+/)?.[0]
      ?.toLowerCase() ?? ""
  );
}

function skipRaw(html: string, tag: string, tagEnd: number): number | null {
  const lower = tag.toLowerCase();
  if (lower !== "script" && lower !== "style" && lower !== "template")
    return null;
  const close = `</${lower}`;
  const offset = html.indexOf(close, tagEnd);
  return offset === -1 ? null : offset + close.length;
}

export interface RootSpan {
  openStart: number;
  openEnd: number;
  closeStart: number;
  closeEnd: number;
  name: string;
}

export function findCompositionRoot(html: string): RootSpan | null {
  let cursor = 0;
  while (cursor < html.length) {
    const tagStart = html.indexOf("<", cursor);
    if (tagStart === -1) break;
    if (html.startsWith("<!--", tagStart)) {
      const end = html.indexOf("-->", tagStart);
      cursor = end === -1 ? html.length : end + 3;
      continue;
    }
    if (html.startsWith("<!", tagStart) || html.startsWith("<?", tagStart)) {
      cursor = findTagEnd(html, tagStart) ?? html.length;
      continue;
    }
    if (html.startsWith("</", tagStart)) {
      cursor = findTagEnd(html, tagStart) ?? html.length;
      continue;
    }
    const tagEnd = findTagEnd(html, tagStart);
    if (tagEnd === null) break;
    const tag = html.slice(tagStart, tagEnd);
    const name = tagName(tag);
    if (!name) {
      cursor = tagEnd;
      continue;
    }
    const skipped = skipRaw(html, name, tagEnd);
    if (skipped !== null) {
      cursor = skipped;
      continue;
    }
    if (tag.toLowerCase().includes("data-composition-id")) {
      const closeStart = findMatchingClose(html, name, tagEnd);
      if (closeStart !== null) {
        const closeEnd = findTagEnd(html, closeStart) ?? html.length;
        return {
          openStart: tagStart,
          openEnd: tagEnd,
          closeStart,
          closeEnd,
          name,
        };
      }
    }
    cursor = tagEnd;
  }
  return null;
}

function findMatchingClose(
  html: string,
  name: string,
  start: number,
): number | null {
  let depth = 1;
  let cursor = start;
  const openPrefix = `<${name}`;
  const closePrefix = `</${name}`;
  while (cursor < html.length) {
    const tagStart = html.indexOf("<", cursor);
    if (tagStart === -1) return null;
    if (html.startsWith("<!--", tagStart)) {
      const end = html.indexOf("-->", tagStart);
      if (end === -1) return null;
      cursor = end + 3;
      continue;
    }
    if (html.startsWith("<!", tagStart) || html.startsWith("<?", tagStart)) {
      cursor = findTagEnd(html, tagStart) ?? html.length;
      continue;
    }
    const tagEnd = findTagEnd(html, tagStart);
    if (tagEnd === null) return null;
    if (html.startsWith("</", tagStart)) {
      if (
        html.slice(tagStart, tagStart + closePrefix.length).toLowerCase() ===
        closePrefix
      ) {
        const after = html[tagStart + closePrefix.length] ?? "";
        if (!/[A-Za-z0-9-]/.test(after)) {
          depth -= 1;
          if (depth === 0) return tagStart;
        }
      }
      cursor = tagEnd;
      continue;
    }
    const lower = html.slice(tagStart, tagEnd).toLowerCase();
    if (lower.startsWith(openPrefix)) {
      const after = html[tagStart + openPrefix.length] ?? "";
      if (!/[A-Za-z0-9-]/.test(after)) {
        const selfClosing = lower.trimEnd().endsWith("/>");
        if (!selfClosing) depth += 1;
      }
    }
    cursor = tagEnd;
  }
  return null;
}

export function parseTagAttrs(tag: string): Map<string, string> {
  const attrs = new Map<string, string>();
  const body = tag.replace(/^<[A-Za-z0-9-]+/, "").replace(/\/?>$/, "");
  const pattern =
    /([A-Za-z_:][A-Za-z0-9_.:-]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g;
  let match = pattern.exec(body);
  while (match) {
    const name = match[1].toLowerCase();
    const value = match[2] ?? match[3] ?? match[4] ?? "";
    if (!attrs.has(name)) attrs.set(name, value);
    match = pattern.exec(body);
  }
  return attrs;
}

export function listRootAudioClips(html: string): TimelineAudioClip[] {
  const root = findCompositionRoot(html);
  if (!root) return [];
  const clips: TimelineAudioClip[] = [];
  let cursor = root.openEnd;
  let depth = 0;
  while (cursor < root.closeStart) {
    const tagStart = html.indexOf("<", cursor);
    if (tagStart === -1 || tagStart >= root.closeStart) break;
    if (html.startsWith("<!--", tagStart)) {
      const end = html.indexOf("-->", tagStart);
      cursor = end === -1 ? root.closeStart : end + 3;
      continue;
    }
    const tagEnd = findTagEnd(html, tagStart);
    if (tagEnd === null) break;
    const tag = html.slice(tagStart, tagEnd);
    if (tag.startsWith("</")) {
      depth = Math.max(0, depth - 1);
      cursor = tagEnd;
      continue;
    }
    const name = tagName(tag);
    const skipped = skipRaw(html, name, tagEnd);
    if (skipped !== null) {
      cursor = skipped;
      continue;
    }
    const selfClosing = /\/\s*>$/.test(tag);
    if (name === "audio" && depth === 0) {
      const closeStart = findMatchingClose(html, "audio", tagEnd);
      const closeEnd =
        closeStart === null
          ? tagEnd
          : (findTagEnd(html, closeStart) ?? html.length);
      const attrs = parseTagAttrs(tag);
      clips.push({
        id: attrs.get("id") ?? "",
        src: attrs.get("src") ?? "",
        start: Number(attrs.get("data-start") ?? 0) || 0,
        duration: Number(attrs.get("data-duration") ?? 0) || 0,
        trackIndex: Number(attrs.get("data-track-index") ?? 0) || 0,
      });
      cursor = closeEnd;
      continue;
    }
    if (!selfClosing) depth += 1;
    cursor = tagEnd;
  }
  return clips;
}

function isVoiceClip(clip: TimelineAudioClip): boolean {
  const text = `${clip.id} ${clip.src}`.toLowerCase();
  return (
    text.includes("voice") ||
    text.includes("narration") ||
    text.includes("tts") ||
    text.includes(" vo-")
  );
}

export function chooseMusicLane(
  clips: TimelineAudioClip[],
  start: number,
  end: number,
): number {
  const byLane = new Map<number, TimelineAudioClip[]>();
  for (const clip of clips) {
    const list = byLane.get(clip.trackIndex) ?? [];
    list.push(clip);
    byLane.set(clip.trackIndex, list);
  }
  const overlaps = (clip: TimelineAudioClip) =>
    start < clip.start + clip.duration - 0.0005 && end > clip.start + 0.0005;
  const preferred: number[] = [];
  for (const [lane, laneClips] of byLane) {
    const allMusic = laneClips.every((clip) => !isVoiceClip(clip));
    const hasMusic = laneClips.some((clip) => !isVoiceClip(clip));
    const overlap = laneClips.some((clip) => overlaps(clip));
    if (allMusic && hasMusic && !overlap) preferred.push(lane);
  }
  preferred.sort((a, b) => a - b);
  if (preferred.length > 0) return preferred[0];
  const used = [...byLane.keys()].sort((a, b) => a - b);
  let candidate = 0;
  while (used.includes(candidate)) candidate += 1;
  return candidate;
}

export function insertAudioClip(html: string, spec: AudioClipSpec): string {
  if (!spec.id.trim()) throw new Error("audio clip id is empty");
  if (!spec.src.trim()) throw new Error("audio clip src is empty");
  if (!Number.isFinite(spec.start) || spec.start < 0)
    throw new Error("audio clip start must be zero or greater");
  if (!Number.isFinite(spec.duration) || spec.duration < MIN_CLIP_SECONDS)
    throw new Error(
      `audio clip duration must be at least ${MIN_CLIP_SECONDS} s`,
    );
  if (!Number.isFinite(spec.volume) || spec.volume < 0 || spec.volume > 1)
    throw new Error("audio clip volume must be between 0% and 100%");
  if (spec.start + spec.duration > 600)
    throw new Error("audio clip would end past the 600 s maximum");
  const root = findCompositionRoot(html);
  if (!root)
    throw new Error("index.html has no element with data-composition-id");
  for (const needle of [`id="${spec.id}"`, `id='${spec.id}'`]) {
    if (html.includes(needle))
      throw new Error(
        `a clip with id '${spec.id}' already exists in index.html`,
      );
  }
  let element = `<audio id="${attrEscape(spec.id)}" class="clip"`;
  const name = spec.name?.trim();
  if (name) element += ` data-name="${attrEscape(name)}"`;
  element += ` src="${attrEscape(spec.src)}" data-start="${formatSeconds(spec.start)}" data-duration="${formatSeconds(Math.max(spec.duration, MIN_CLIP_SECONDS))}"`;
  if ((spec.mediaStart ?? 0) > 0.0005)
    element += ` data-media-start="${formatSeconds(spec.mediaStart ?? 0)}"`;
  element += ` data-track-index="${spec.trackIndex}" data-volume="${formatSeconds(Math.min(1, Math.max(0, spec.volume)))}"`;
  if (spec.muted) element += " muted";
  element += "></audio>";
  const lineStart = Math.max(
    0,
    html.lastIndexOf("\n", root.closeStart - 1) + 1,
  );
  const prefix = html.slice(lineStart, root.closeStart);
  let insertAt: number;
  let insertText: string;
  if (/^\s*$/.test(prefix)) {
    insertAt = lineStart;
    insertText = `${prefix}  ${element}\n`;
  } else {
    insertAt = root.closeStart;
    insertText = `\n${element}\n`;
  }
  return html.slice(0, insertAt) + insertText + html.slice(insertAt);
}

export function rootDuration(html: string): number | null {
  const root = findCompositionRoot(html);
  if (!root) return null;
  const attrs = parseTagAttrs(html.slice(root.openStart, root.openEnd));
  const value = Number(attrs.get("data-duration"));
  return Number.isFinite(value) && value > 0 ? value : null;
}

export function setRootDuration(html: string, duration: number): string {
  const root = findCompositionRoot(html);
  if (!root) return html;
  const tag = html.slice(root.openStart, root.openEnd);
  const replaced = tag.replace(
    /(\bdata-duration\s*=\s*["'])([^"']*)(["'])/i,
    `$1${formatSeconds(duration)}$3`,
  );
  if (replaced === tag) return html;
  return html.slice(0, root.openStart) + replaced + html.slice(root.openEnd);
}

export interface AddMusicResult {
  clipId: string;
  file: string;
  title: string;
  start: number;
  duration: number;
  trackIndex: number;
  volume: number;
  metadataPath: string;
  extendedDuration: number | null;
  projectDir: string;
}

export function addMusicToProject(
  projectDir: string,
  sourcePath: string,
  probe: AudioProbe,
  options: {
    name?: string;
    start: number;
    duration?: number;
    volume: number;
  },
): AddMusicResult {
  const imported = importMusicFile(projectDir, sourcePath, probe, options.name);
  const entry = imported.entry;
  const mediaDuration = probe.duration;
  if (!(mediaDuration > 0))
    throw new Error("could not determine the audio duration with ffprobe");
  const duration = options.duration ?? mediaDuration;
  if (!Number.isFinite(duration) || duration < MIN_CLIP_SECONDS)
    throw new Error(`duration must be at least ${MIN_CLIP_SECONDS} s`);
  if (duration > mediaDuration + 0.005)
    throw new Error(
      `duration ${formatSeconds(duration)} s exceeds the audio length ${formatSeconds(mediaDuration)} s`,
    );
  const index = join(projectDir, "index.html");
  if (!existsSync(index))
    throw new Error("project has no index.html (is this a Framekit project?)");
  const html = readFileSync(index, "utf8");
  const expectedSha = sha256Hex(html);
  const clips = listRootAudioClips(html);
  const trackIndex = chooseMusicLane(
    clips,
    options.start,
    options.start + duration,
  );
  const clipId = `music-${randomUUID().replace(/-/g, "").slice(0, 8)}`;
  let patched = insertAudioClip(html, {
    id: clipId,
    src: entry.file,
    start: options.start,
    duration,
    mediaStart: 0,
    trackIndex,
    volume: options.volume,
    name: options.name?.trim() || entry.title,
  });
  const end = options.start + duration;
  const currentRoot = rootDuration(html) ?? 0;
  let extendedDuration: number | null = null;
  if (end > currentRoot + 0.0005) {
    extendedDuration = Math.min(600, Math.ceil(end * 100) / 100);
    patched = setRootDuration(patched, extendedDuration);
  }
  const metaPath = join(projectDir, ".framekit/project.json");
  let metaText: string | null = null;
  if (existsSync(metaPath)) {
    try {
      const meta = JSON.parse(readFileSync(metaPath, "utf8")) as Record<
        string,
        unknown
      >;
      if (extendedDuration !== null) meta.duration = extendedDuration;
      meta.updatedAt = new Date().toISOString().replace(/\.\d+Z$/, "Z");
      metaText = `${JSON.stringify(meta, null, 2)}\n`;
    } catch {
      metaText = null;
    }
  }
  const current = readFileSync(index, "utf8");
  if (sha256Hex(current) !== expectedSha) {
    throw new Error(
      "index.html changed while editing — reload the project and try again",
    );
  }
  atomicWrite(index, patched);
  if (metaText !== null) atomicWrite(metaPath, metaText);
  return {
    clipId,
    file: entry.file,
    title: entry.title,
    start: options.start,
    duration,
    trackIndex,
    volume: options.volume,
    metadataPath: AUDIO_LIBRARY_FILE,
    extendedDuration,
    projectDir,
  };
}
