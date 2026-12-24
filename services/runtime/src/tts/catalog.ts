// Curated Kokoro voice catalog (mirrors apps/desktop/resources/kokoro-voices.json).

import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

export const KOKORO_COMPONENT = "kokoro";
export const KOKORO_COMPONENT_VERSION = "1.0.0";
export const KOKORO_MODEL_DIR = "models/kokoro";
export const KOKORO_VOICES_DIR = "voices";
export const KOKORO_DEFAULT_VOICE = "af_heart";
export const KOKORO_SPEED_MIN = 0.5;
export const KOKORO_SPEED_MAX = 2.0;
export const KOKORO_SPEED_DEFAULT = 1.0;
export const KOKORO_SAMPLE_RATE = 24_000;
export const MAX_SCRIPT_CHARS = 20_000;
export const KOKORO_VOICES_FILE = "kokoro-voices.json";

export interface VoiceInfo {
  id: string;
  name: string;
  language: string;
  languageLabel: string;
  gender: string;
  targetQuality: string;
  overallGrade: string;
  recommended: boolean;
  sampleText: string;
  file: string;
  sizeBytes: number;
  sha256: string;
  url?: string;
}

export interface VoiceCatalog {
  schemaVersion: number;
  engine: string;
  model: string;
  revision: string;
  dtype: string;
  license: string;
  source: string;
  defaultVoice: string;
  sampleRate: number;
  voices: VoiceInfo[];
}

export function readCatalogFile(path: string): VoiceCatalog | null {
  try {
    if (!existsSync(path)) return null;
    const parsed = JSON.parse(
      readFileSync(path, "utf8"),
    ) as Partial<VoiceCatalog>;
    if (!Array.isArray(parsed.voices)) return null;
    const voices: VoiceInfo[] = [];
    for (const raw of parsed.voices) {
      if (!raw || typeof raw !== "object") continue;
      const item = raw as unknown as Record<string, unknown>;
      if (typeof item.id !== "string" || typeof item.file !== "string")
        continue;
      voices.push({
        id: item.id,
        name: typeof item.name === "string" ? item.name : item.id,
        language: typeof item.language === "string" ? item.language : "en-us",
        languageLabel:
          typeof item.languageLabel === "string"
            ? item.languageLabel
            : "American English",
        gender: typeof item.gender === "string" ? item.gender : "Female",
        targetQuality:
          typeof item.targetQuality === "string" ? item.targetQuality : "",
        overallGrade:
          typeof item.overallGrade === "string" ? item.overallGrade : "",
        recommended: item.recommended === true,
        sampleText:
          typeof item.sampleText === "string"
            ? item.sampleText
            : `Hi, I'm ${typeof item.name === "string" ? item.name : item.id}.`,
        file: item.file,
        sizeBytes: typeof item.sizeBytes === "number" ? item.sizeBytes : 0,
        sha256: typeof item.sha256 === "string" ? item.sha256 : "",
        url: typeof item.url === "string" ? item.url : undefined,
      });
    }
    if (voices.length === 0) return null;
    const defaultVoice =
      typeof parsed.defaultVoice === "string" &&
      voices.some((voice) => voice.id === parsed.defaultVoice)
        ? parsed.defaultVoice
        : voices[0].id;
    return {
      schemaVersion:
        typeof parsed.schemaVersion === "number" ? parsed.schemaVersion : 1,
      engine:
        typeof parsed.engine === "string"
          ? parsed.engine
          : "Kokoro-82M q8 (ONNX, CPU)",
      model: typeof parsed.model === "string" ? parsed.model : "",
      revision: typeof parsed.revision === "string" ? parsed.revision : "",
      dtype: typeof parsed.dtype === "string" ? parsed.dtype : "q8",
      license:
        typeof parsed.license === "string" ? parsed.license : "Apache-2.0",
      source: typeof parsed.source === "string" ? parsed.source : "",
      defaultVoice,
      sampleRate:
        typeof parsed.sampleRate === "number"
          ? parsed.sampleRate
          : KOKORO_SAMPLE_RATE,
      voices,
    };
  } catch {
    return null;
  }
}

export function loadCatalogFromResources(
  resourcesDir: string,
): VoiceCatalog | null {
  return readCatalogFile(join(resourcesDir, KOKORO_VOICES_FILE));
}

export function validVoiceIds(catalog: VoiceCatalog): string[] {
  return catalog.voices.map((voice) => voice.id);
}

export function findVoice(
  catalog: VoiceCatalog,
  id: string,
): VoiceInfo | undefined {
  return catalog.voices.find((voice) => voice.id === id);
}

export function validIdsHint(catalog: VoiceCatalog): string {
  return `Valid voices: ${validVoiceIds(catalog).join(", ")}.`;
}

/** explicit (ignoring empty/"default") → project → app default → catalog default. */
export function resolveVoice(
  catalog: VoiceCatalog,
  explicit: string | null | undefined,
  projectDefault: string | null | undefined,
  appDefault: string | null | undefined,
): string {
  for (const candidate of [explicit, projectDefault, appDefault]) {
    const value = typeof candidate === "string" ? candidate.trim() : "";
    if (!value || value.toLowerCase() === "default") continue;
    if (findVoice(catalog, value)) return value;
  }
  if (findVoice(catalog, catalog.defaultVoice)) return catalog.defaultVoice;
  return catalog.voices[0]?.id ?? KOKORO_DEFAULT_VOICE;
}

export function describeVoice(voice: VoiceInfo): string {
  return `${voice.id} (${voice.name}, ${voice.languageLabel}, ${voice.gender})`;
}
