// Real Kokoro-82M q8 engine backed by kokoro-js + @huggingface/transformers, fully offline.

import { dirname } from "node:path";

import { KOKORO_SAMPLE_RATE } from "./catalog.ts";

export interface SynthesizeOptions {
  voice: string;
  speed: number;
}

export interface KokoroEngine {
  load(): Promise<void>;
  /** Synthesizes one chunk (already within the model context limit) as mono float samples. */
  synthesize(text: string, options: SynthesizeOptions): Promise<Float32Array>;
}

export interface KokoroEngineConfig {
  modelDir: string;
  voicesDir: string;
  dtype?: string;
}

interface LoadedKokoro {
  generate(
    text: string,
    options: { voice: string; speed: number },
  ): Promise<{ audio: Float32Array; sampling_rate?: number }>;
}

export class RealKokoroEngine implements KokoroEngine {
  private config: KokoroEngineConfig;
  private loaded: LoadedKokoro | null = null;
  private loading: Promise<void> | null = null;

  constructor(config: KokoroEngineConfig) {
    this.config = config;
  }

  async load(): Promise<void> {
    if (this.loaded) return;
    if (this.loading) return this.loading;
    this.loading = this.doLoad().finally(() => {
      this.loading = null;
    });
    return this.loading;
  }

  private async doLoad(): Promise<void> {
    const modelDir = this.config.modelDir;
    const modelId = modelDir.split(/[\\/]/).filter(Boolean).pop() ?? "kokoro";
    const localModelPath = `${dirname(modelDir)}/`;
    // Offline guarantee: no remote model/tokenizer fetches, no remote cache.
    const { env } = await import("@huggingface/transformers");
    env.allowRemoteModels = false;
    env.allowLocalModels = true;
    env.useFSCache = false;
    env.localModelPath = localModelPath;
    // The patch in patches/kokoro-js@1.2.1.patch makes the Node voice loader read this folder
    // instead of the package's bundled voices.
    process.env.FRAMEKIT_KOKORO_VOICES_DIR = this.config.voicesDir;
    const { KokoroTTS } = await import("kokoro-js");
    const tts = (await KokoroTTS.from_pretrained(modelId, {
      dtype: (this.config.dtype ?? "q8") as "q8",
      device: "cpu",
    })) as unknown as LoadedKokoro;
    this.loaded = tts;
  }

  async synthesize(
    text: string,
    options: SynthesizeOptions,
  ): Promise<Float32Array> {
    await this.load();
    if (!this.loaded) {
      throw new Error("Kokoro engine failed to load");
    }
    process.env.FRAMEKIT_KOKORO_VOICES_DIR = this.config.voicesDir;
    const audio = await this.loaded.generate(text, {
      voice: options.voice,
      speed: options.speed,
    });
    if (!audio || !(audio.audio instanceof Float32Array)) {
      throw new Error("Kokoro returned no audio samples");
    }
    if (audio.sampling_rate && audio.sampling_rate !== KOKORO_SAMPLE_RATE) {
      throw new Error(
        `unexpected Kokoro sample rate ${audio.sampling_rate} (expected ${KOKORO_SAMPLE_RATE})`,
      );
    }
    return audio.audio;
  }
}
