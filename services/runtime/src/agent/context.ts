// Framekit context payload handling: system prompt delivery decisions, first-message context
// block, change notes between snapshots and compaction resend.

export interface ContextSkill {
  uid: string;
  name: string;
  title: string;
  description: string;
  version?: string | null;
  tools?: string[];
}

export interface ContextReference {
  name: string;
  kind: string;
  path: string;
  sizeBytes: number;
}

export interface ContextAudioClip {
  id: string;
  start: number;
  duration: number;
  sourceIn: number;
  volume: number;
  muted: boolean;
  trackIndex: number;
}

export interface ContextAudioFile {
  file: string;
  kind: string;
  origin: string;
  durationSeconds: number | null;
  clips: ContextAudioClip[];
}

export interface TtsContext {
  installed: boolean;
  status: string;
  defaultVoice?: string | null;
  engine?: string | null;
  voiceName?: string | null;
  voicesCount?: number | null;
}

export interface ContextTemplateValue {
  id: string;
  label: string;
  kind: string;
  value: string;
}

export interface ContextTemplate {
  id: string;
  name: string;
  version: string;
  values: ContextTemplateValue[];
}

export interface ContextSelection {
  kind: string;
  clipId?: string | null;
  label?: string | null;
  clipKind?: string | null;
  trackIndex?: number | null;
  start?: number | null;
  duration?: number | null;
  end?: number | null;
  sourceIn?: number | null;
  src?: string | null;
  selector?: string | null;
  hfId?: string | null;
  playheadSeconds: number;
  playheadFrame: number;
  timecode: string;
}

export interface ContextSnapshot {
  projectId: string;
  name: string;
  aspect: string;
  width: number;
  height: number;
  fps: number;
  duration: number;
  skills: ContextSkill[];
  tts: TtsContext;
  references: ContextReference[];
  audio: ContextAudioFile[];
  selection: ContextSelection | string | null;
  model: string | null;
  template?: ContextTemplate | null;
}

export interface AgentContextPayload {
  version: number;
  fingerprint: string;
  snapshot: ContextSnapshot;
  block: string;
}

/** Escapes untrusted values in `<framekit_context>` blocks and notes. */
export function escapeContextValue(value: string): string {
  return value.replace(/[&<>"']/g, (char) =>
    char === "&"
      ? "&amp;"
      : char === "<"
        ? "&lt;"
        : char === ">"
          ? "&gt;"
          : char === '"'
            ? "&quot;"
            : "&apos;",
  );
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function stringOrNull(value: unknown): string | null {
  return typeof value === "string" && value.length > 0 ? value : null;
}

function numberOr(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function parseSelection(raw: unknown): ContextSelection | string | null {
  if (typeof raw === "string") return raw.length > 0 ? raw : null;
  if (!isRecord(raw)) return null;
  const kind = typeof raw.kind === "string" ? raw.kind : "timecode";
  const optionalString = (value: unknown): string | null =>
    typeof value === "string" && value.length > 0 ? value : null;
  const optionalNumber = (value: unknown): number | null =>
    typeof value === "number" && Number.isFinite(value) ? value : null;
  return {
    kind,
    clipId: optionalString(raw.clipId),
    label: optionalString(raw.label),
    clipKind: optionalString(raw.clipKind),
    trackIndex: optionalNumber(raw.trackIndex),
    start: optionalNumber(raw.start),
    duration: optionalNumber(raw.duration),
    end: optionalNumber(raw.end),
    sourceIn: optionalNumber(raw.sourceIn),
    src: optionalString(raw.src),
    selector: optionalString(raw.selector),
    hfId: optionalString(raw.hfId),
    playheadSeconds: numberOr(raw.playheadSeconds, 0),
    playheadFrame: numberOr(raw.playheadFrame, 0),
    timecode: typeof raw.timecode === "string" ? raw.timecode : "00:00.00",
  };
}

export function selectionSummary(
  selection: ContextSelection | string | null,
): string {
  if (selection === null) return "none";
  if (typeof selection === "string") {
    return selection.trim() ? escapeContextValue(selection) : "none";
  }
  const playhead = `playhead ${escapeContextValue(selection.timecode)} (${selection.playheadSeconds} s, frame ${selection.playheadFrame})`;
  if (selection.kind === "clip") {
    const clipId = selection.clipId ?? "?";
    const label = selection.label ?? clipId;
    const kind = selection.clipKind ?? "clip";
    const start = selection.start ?? 0;
    const end = selection.end ?? start + (selection.duration ?? 0);
    const track =
      typeof selection.trackIndex === "number" ? selection.trackIndex + 1 : 0;
    const sourceIn =
      typeof selection.sourceIn === "number" && selection.sourceIn > 0.0005
        ? `, source in ${selection.sourceIn} s`
        : "";
    const src = selection.src
      ? `, file ${escapeContextValue(selection.src)}`
      : "";
    const selector = selection.selector
      ? `, selector ${escapeContextValue(selection.selector)}`
      : "";
    const hfId = selection.hfId
      ? `, data-hf-id ${escapeContextValue(selection.hfId)}`
      : "";
    return `clip ${escapeContextValue(clipId)} "${escapeContextValue(label)}" (${escapeContextValue(kind)}, track ${track}, ${start}–${end} s${sourceIn}${src}${selector}${hfId}); ${playhead}`;
  }
  return `timecode ${playhead}`;
}

/** Strict-ish parser for the Rust-built AgentContext JSON; returns null when malformed. */
export function parseAgentContext(raw: unknown): AgentContextPayload | null {
  if (!isRecord(raw)) return null;
  const snapshotRaw = raw.snapshot;
  if (!isRecord(snapshotRaw)) return null;
  const skillsRaw = Array.isArray(snapshotRaw.skills) ? snapshotRaw.skills : [];
  const skills: ContextSkill[] = [];
  for (const skill of skillsRaw) {
    if (!isRecord(skill) || typeof skill.uid !== "string") continue;
    skills.push({
      uid: skill.uid,
      name: typeof skill.name === "string" ? skill.name : skill.uid,
      title: typeof skill.title === "string" ? skill.title : skill.uid,
      description:
        typeof skill.description === "string" ? skill.description : "",
      version: stringOrNull(skill.version),
      tools: Array.isArray(skill.tools)
        ? skill.tools.filter(
            (value): value is string => typeof value === "string",
          )
        : [],
    });
  }
  const referencesRaw = Array.isArray(snapshotRaw.references)
    ? snapshotRaw.references
    : [];
  const references: ContextReference[] = [];
  for (const reference of referencesRaw) {
    if (!isRecord(reference) || typeof reference.path !== "string") continue;
    references.push({
      name:
        typeof reference.name === "string" ? reference.name : reference.path,
      kind: typeof reference.kind === "string" ? reference.kind : "file",
      path: reference.path,
      sizeBytes: numberOr(reference.sizeBytes, 0),
    });
  }
  const ttsRaw = isRecord(snapshotRaw.tts) ? snapshotRaw.tts : {};
  let template: ContextTemplate | null = null;
  if (isRecord(snapshotRaw.template)) {
    const valuesRaw = Array.isArray(snapshotRaw.template.values)
      ? snapshotRaw.template.values
      : [];
    const values: ContextTemplateValue[] = [];
    for (const item of valuesRaw) {
      if (!isRecord(item) || typeof item.id !== "string") continue;
      values.push({
        id: item.id,
        label: typeof item.label === "string" ? item.label : item.id,
        kind: typeof item.kind === "string" ? item.kind : "text",
        value:
          typeof item.value === "string"
            ? item.value
            : String(item.value ?? ""),
      });
    }
    template = {
      id:
        typeof snapshotRaw.template.id === "string"
          ? snapshotRaw.template.id
          : "",
      name:
        typeof snapshotRaw.template.name === "string"
          ? snapshotRaw.template.name
          : "",
      version:
        typeof snapshotRaw.template.version === "string"
          ? snapshotRaw.template.version
          : "",
      values,
    };
  }
  const audioRaw = Array.isArray(snapshotRaw.audio) ? snapshotRaw.audio : [];
  const audio: ContextAudioFile[] = [];
  for (const item of audioRaw) {
    if (!isRecord(item) || typeof item.file !== "string") continue;
    const clipsRaw = Array.isArray(item.clips) ? item.clips : [];
    const clips: ContextAudioClip[] = [];
    for (const clip of clipsRaw) {
      if (!isRecord(clip) || typeof clip.id !== "string") continue;
      clips.push({
        id: clip.id,
        start: numberOr(clip.start, 0),
        duration: numberOr(clip.duration, 0),
        sourceIn: numberOr(clip.sourceIn, 0),
        volume: numberOr(clip.volume, 1),
        muted: clip.muted === true,
        trackIndex: numberOr(clip.trackIndex, 0),
      });
    }
    audio.push({
      file: item.file,
      kind: typeof item.kind === "string" ? item.kind : "music",
      origin: typeof item.origin === "string" ? item.origin : "",
      durationSeconds:
        typeof item.durationSeconds === "number" &&
        Number.isFinite(item.durationSeconds)
          ? item.durationSeconds
          : null,
      clips,
    });
  }
  const snapshot: ContextSnapshot = {
    projectId:
      typeof snapshotRaw.projectId === "string" ? snapshotRaw.projectId : "",
    name: typeof snapshotRaw.name === "string" ? snapshotRaw.name : "",
    aspect:
      typeof snapshotRaw.aspect === "string" ? snapshotRaw.aspect : "16:9",
    width: numberOr(snapshotRaw.width, 1920),
    height: numberOr(snapshotRaw.height, 1080),
    fps: numberOr(snapshotRaw.fps, 30),
    duration: numberOr(snapshotRaw.duration, 10),
    skills,
    tts: {
      installed: ttsRaw.installed === true,
      status:
        typeof ttsRaw.status === "string" ? ttsRaw.status : "not installed",
      defaultVoice: stringOrNull(ttsRaw.defaultVoice),
      engine: stringOrNull(ttsRaw.engine),
      voiceName: stringOrNull(ttsRaw.voiceName),
      voicesCount:
        typeof ttsRaw.voicesCount === "number" &&
        Number.isFinite(ttsRaw.voicesCount)
          ? ttsRaw.voicesCount
          : null,
    },
    references,
    audio,
    selection: parseSelection(snapshotRaw.selection),
    model: stringOrNull(snapshotRaw.model),
    template,
  };
  const block =
    typeof raw.block === "string" && raw.block.includes("<framekit_context>")
      ? raw.block
      : renderContextBlock(snapshot);
  return {
    version: numberOr(raw.version, 1),
    fingerprint:
      typeof raw.fingerprint === "string"
        ? raw.fingerprint
        : JSON.stringify(snapshot),
    snapshot,
    block,
  };
}

export function renderContextBlock(snapshot: ContextSnapshot): string {
  const esc = escapeContextValue;
  const lines: string[] = ["<framekit_context>"];
  lines.push(
    `Project: ${esc(snapshot.name)} (${esc(snapshot.aspect)}, ${snapshot.width}x${snapshot.height}, ${snapshot.fps} fps, ${snapshot.duration} s)`,
  );
  lines.push(
    "Files: AGENTS.md (project brief), design.md (style brief), index.html (root composition)",
  );
  if (snapshot.template) {
    lines.push(
      `Template: ${esc(snapshot.template.name)} (${esc(snapshot.template.id)} v${esc(snapshot.template.version)}) — preserve these values unless the user asks to change them:`,
    );
    for (const value of snapshot.template.values) {
      lines.push(
        `- ${esc(value.label)} (${esc(value.id)}): ${esc(value.value)}`,
      );
    }
  }
  lines.push(
    "Active skills (call `framekit skill get <uid>` for the full instructions):",
  );
  for (const skill of snapshot.skills) {
    const version = skill.version ? ` v${esc(skill.version)}` : "";
    lines.push(
      `- ${esc(skill.uid)} — ${esc(skill.title)}${version} · ${esc(skill.description)}`,
    );
  }
  lines.push(
    "Mandatory: every video task must load `framekit/hyperframes` first (plus any relevant HyperFrames sibling skills) with `framekit skill get <uid>` before writing or editing composition HTML.",
  );
  if (snapshot.tts.installed) {
    const engine = esc(snapshot.tts.engine ?? "Kokoro-82M q8");
    const voice = snapshot.tts.defaultVoice
      ? `${esc(snapshot.tts.defaultVoice)}${snapshot.tts.voiceName ? ` (${esc(snapshot.tts.voiceName)})` : ""}`
      : "no default voice";
    const voices =
      typeof snapshot.tts.voicesCount === "number"
        ? ` · ${snapshot.tts.voicesCount} English voices`
        : "";
    lines.push(`TTS: installed · ${engine} · default voice ${voice}${voices}`);
    lines.push(
      'TTS command: framekit tts "text" --voice default --output assets/voice/<name>.wav --json (or omit --voice for the default). Insert voiceovers as a root-level <audio id="voice-…" class="clip" src="assets/voice/…" data-start="0" data-duration="<seconds>" data-track-index="<free lane>" data-volume="1"></audio>. Never run `npx hyperframes tts` or `framekit hf tts`.',
    );
  } else {
    lines.push(
      `TTS: Not installed (${esc(snapshot.tts.status)}). Do not promise voiceovers; tell the user to install Kokoro in Voices.`,
    );
  }
  if (snapshot.audio.length > 0) {
    lines.push(
      "Audio files (do not remove, overwrite, retime, mute or re-volume the user's music or voiceovers unless asked; add local music only from the project or `framekit audio add`):",
    );
    for (const file of snapshot.audio) {
      const duration =
        file.durationSeconds !== null
          ? ` · ${file.durationSeconds.toFixed(1)} s`
          : "";
      const origin = file.origin ? `, ${esc(file.origin)}` : "";
      let line = `- ${esc(file.file)} (${esc(file.kind)}${duration}${origin})`;
      if (file.clips.length > 0) {
        const clips = file.clips
          .map((clip) => {
            const parts = [
              `${esc(clip.id)} start ${clip.start} s`,
              `duration ${clip.duration} s`,
            ];
            if (clip.sourceIn > 0.0005)
              parts.push(`trim in ${clip.sourceIn} s`);
            if (Math.abs(clip.volume - 1) > 0.005)
              parts.push(`volume ${Math.round(clip.volume * 100)}%`);
            if (clip.muted) parts.push("muted");
            parts.push(`lane ${clip.trackIndex}`);
            return parts.join(", ");
          })
          .join("; ");
        line += ` — clips: ${clips}`;
      }
      lines.push(line);
    }
    lines.push(
      'Audio clips must be root-level <audio class="clip"> children of the composition root with unique ids and non-overlapping lanes.',
    );
  }
  if (snapshot.references.length === 0) {
    lines.push("References: none");
  } else {
    lines.push("References:");
    for (const reference of snapshot.references) {
      lines.push(
        `- ${esc(reference.path)} (${esc(reference.kind)}, ${reference.sizeBytes} bytes)`,
      );
    }
  }
  lines.push(`Timeline selection: ${selectionSummary(snapshot.selection)}`);
  lines.push("</framekit_context>");
  return lines.join("\n");
}

/** Returns the change lines between two snapshots (empty when nothing contextual changed). */
export function contextChangeLines(
  previous: ContextSnapshot,
  next: ContextSnapshot,
): string[] {
  const esc = escapeContextValue;
  const lines: string[] = [];
  if (previous.name !== next.name) {
    lines.push(`Project renamed: ${esc(previous.name)} → ${esc(next.name)}`);
  }
  if (
    previous.aspect !== next.aspect ||
    previous.width !== next.width ||
    previous.height !== next.height ||
    previous.fps !== next.fps ||
    Math.abs(previous.duration - next.duration) > 0.001
  ) {
    lines.push(
      `Project settings: ${esc(previous.aspect)} ${previous.width}x${previous.height} ${previous.fps} fps ${previous.duration} s → ${esc(next.aspect)} ${next.width}x${next.height} ${next.fps} fps ${next.duration} s`,
    );
  }
  const prevSkills = new Map(
    previous.skills.map((skill) => [skill.uid, skill]),
  );
  const nextSkills = new Map(next.skills.map((skill) => [skill.uid, skill]));
  const added = [...nextSkills.keys()].filter((uid) => !prevSkills.has(uid));
  const removed = [...prevSkills.keys()].filter((uid) => !nextSkills.has(uid));
  if (added.length > 0)
    lines.push(`Skills enabled: ${added.map(esc).join(", ")}`);
  if (removed.length > 0) {
    lines.push(`Skills disabled/removed: ${removed.map(esc).join(", ")}`);
  }
  for (const [uid, skill] of nextSkills) {
    const old = prevSkills.get(uid);
    if (
      old &&
      (old.description !== skill.description ||
        old.version !== skill.version ||
        old.title !== skill.title)
    ) {
      lines.push(`Skill updated: ${esc(uid)}`);
    }
  }
  if (previous.tts.installed !== next.tts.installed) {
    lines.push(
      `TTS: ${previous.tts.installed ? "installed" : "not installed"} → ${next.tts.installed ? esc(next.tts.defaultVoice ?? "installed") : "not installed"}`,
    );
  } else if (previous.tts.defaultVoice !== next.tts.defaultVoice) {
    lines.push(
      `TTS default voice: ${esc(previous.tts.defaultVoice ?? "none")} → ${esc(next.tts.defaultVoice ?? "none")}`,
    );
  } else if (previous.tts.status !== next.tts.status) {
    lines.push(
      `TTS status: ${esc(previous.tts.status)} → ${esc(next.tts.status)}`,
    );
  }
  const prevRefs = previous.references.map((reference) => reference.path);
  const nextRefs = next.references.map((reference) => reference.path);
  if (prevRefs.join("\n") !== nextRefs.join("\n")) {
    const addedRefs = nextRefs
      .filter((path) => !prevRefs.includes(path))
      .map(esc);
    const removedRefs = prevRefs
      .filter((path) => !nextRefs.includes(path))
      .map(esc);
    if (addedRefs.length > 0) {
      lines.push(`References added: ${addedRefs.join(", ")}`);
    }
    if (removedRefs.length > 0) {
      lines.push(`References removed: ${removedRefs.join(", ")}`);
    }
  }
  if (JSON.stringify(previous.audio) !== JSON.stringify(next.audio)) {
    const prevFiles = new Map(previous.audio.map((file) => [file.file, file]));
    const nextFiles = new Map(next.audio.map((file) => [file.file, file]));
    for (const [file, entry] of nextFiles) {
      if (!prevFiles.has(file))
        lines.push(`Audio added: ${esc(file)} (${esc(entry.kind)})`);
    }
    for (const file of prevFiles.keys()) {
      if (!nextFiles.has(file)) lines.push(`Audio removed: ${esc(file)}`);
    }
    for (const [file, nextFile] of nextFiles) {
      const prevFile = prevFiles.get(file);
      if (!prevFile) continue;
      if (
        prevFile.durationSeconds !== nextFile.durationSeconds ||
        prevFile.kind !== nextFile.kind ||
        prevFile.origin !== nextFile.origin
      ) {
        lines.push(`Audio file updated: ${esc(file)} (${esc(nextFile.kind)})`);
      }
      const prevClips = new Map(prevFile.clips.map((clip) => [clip.id, clip]));
      const nextClips = new Map(nextFile.clips.map((clip) => [clip.id, clip]));
      for (const [id, clip] of nextClips) {
        if (!prevClips.has(id))
          lines.push(
            `Audio clip added: ${esc(id)} (${esc(nextFile.kind)}) at ${clip.start} s`,
          );
      }
      for (const id of prevClips.keys()) {
        if (!nextClips.has(id)) lines.push(`Audio clip removed: ${esc(id)}`);
      }
      for (const [id, clip] of nextClips) {
        const old = prevClips.get(id);
        if (!old) continue;
        const changes: string[] = [];
        if (Math.abs(old.start - clip.start) > 0.0005)
          changes.push(`start ${old.start} → ${clip.start} s`);
        if (Math.abs(old.duration - clip.duration) > 0.0005)
          changes.push(`duration ${old.duration} → ${clip.duration} s`);
        if (Math.abs(old.sourceIn - clip.sourceIn) > 0.0005)
          changes.push(`trim in ${old.sourceIn} → ${clip.sourceIn} s`);
        if (Math.abs(old.volume - clip.volume) > 0.0005)
          changes.push(
            `volume ${Math.round(old.volume * 100)}% → ${Math.round(clip.volume * 100)}%`,
          );
        if (old.muted !== clip.muted)
          changes.push(clip.muted ? "muted" : "unmuted");
        if (old.trackIndex !== clip.trackIndex)
          changes.push(`lane ${old.trackIndex} → ${clip.trackIndex}`);
        if (changes.length > 0)
          lines.push(`Audio clip updated: ${esc(id)} (${changes.join(", ")})`);
      }
    }
  }
  if (JSON.stringify(previous.selection) !== JSON.stringify(next.selection)) {
    lines.push(
      `Timeline selection: ${selectionSummary(previous.selection)} → ${selectionSummary(next.selection)}`,
    );
  }
  const prevTemplate = previous.template ?? null;
  const nextTemplate = next.template ?? null;
  if (JSON.stringify(prevTemplate) !== JSON.stringify(nextTemplate)) {
    if (prevTemplate && nextTemplate) {
      if (
        prevTemplate.id !== nextTemplate.id ||
        prevTemplate.name !== nextTemplate.name ||
        prevTemplate.version !== nextTemplate.version
      ) {
        lines.push(
          `Template: ${esc(prevTemplate.name)} (${esc(prevTemplate.id)}) → ${esc(nextTemplate.name)} (${esc(nextTemplate.id)})`,
        );
      }
      for (const value of nextTemplate.values) {
        const oldValue = prevTemplate.values.find(
          (item) => item.id === value.id,
        );
        if (!oldValue) {
          lines.push(
            `Template value added ${esc(value.label)} (${esc(value.id)}): ${esc(value.value)}`,
          );
        } else if (oldValue.value !== value.value) {
          lines.push(
            `Template value ${esc(value.label)} (${esc(value.id)}): ${esc(oldValue.value)} → ${esc(value.value)}`,
          );
        }
      }
      for (const oldValue of prevTemplate.values) {
        if (!nextTemplate.values.some((item) => item.id === oldValue.id)) {
          lines.push(
            `Template value removed ${esc(oldValue.label)} (${esc(oldValue.id)})`,
          );
        }
      }
    } else if (!prevTemplate && nextTemplate) {
      lines.push(
        `Template: ${esc(nextTemplate.name)} (${esc(nextTemplate.id)})`,
      );
    } else if (prevTemplate && !nextTemplate) {
      lines.push(
        `Template removed: ${esc(prevTemplate.name)} (${esc(prevTemplate.id)})`,
      );
    }
  }
  return lines;
}

export function wrapContextNote(lines: string[]): string {
  return `<framekit_context_note>\n${lines.join("\n")}\n</framekit_context_note>`;
}
