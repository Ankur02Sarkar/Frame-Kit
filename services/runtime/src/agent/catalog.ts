// ACP config-option normalization, model catalog derivation and persistent cache with
// TTL + exponential backoff. Pure helpers are exported for tests and reused by agent-host.

import {
  existsSync,
  mkdirSync,
  readFileSync,
  renameSync,
  writeFileSync,
} from "node:fs";
import { dirname } from "node:path";

import type {
  ConfigOption,
  ConfigOptionChoice,
  HarnessId,
  ModelCatalog,
} from "./types.ts";

export const CATALOG_TTL_MS = 6 * 60 * 60 * 1000;
export const BACKOFF_MS = [30_000, 60_000, 300_000, 900_000, 1_800_000];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function parseChoice(
  entry: unknown,
  group?: string,
): ConfigOptionChoice | null {
  if (!isRecord(entry)) return null;
  if (typeof entry.value !== "string") return null;
  const name = typeof entry.name === "string" ? entry.name : entry.value;
  const description =
    typeof entry.description === "string" ? entry.description : null;
  return {
    value: entry.value,
    name,
    description,
    group: group ?? null,
  };
}

/** Flattens flat and grouped select options, deduping by value (first wins). */
export function normalizeChoices(rawOptions: unknown): ConfigOptionChoice[] {
  const out: ConfigOptionChoice[] = [];
  const seen = new Set<string>();
  const push = (choice: ConfigOptionChoice | null) => {
    if (!choice || seen.has(choice.value)) return;
    seen.add(choice.value);
    out.push(choice);
  };
  if (!Array.isArray(rawOptions)) return out;
  for (const entry of rawOptions) {
    if (!isRecord(entry)) continue;
    if (typeof entry.value === "string") {
      push(parseChoice(entry));
      continue;
    }
    if (Array.isArray(entry.options)) {
      const group =
        typeof entry.name === "string"
          ? entry.name
          : typeof entry.group === "string"
            ? entry.group
            : typeof entry.title === "string"
              ? entry.title
              : undefined;
      for (const nested of entry.options) {
        const choice = parseChoice(nested, group);
        if (choice) {
          choice.name = group ? `${choice.name} · ${group}` : choice.name;
        }
        push(choice);
      }
    }
  }
  return out;
}

export function normalizeConfigOptions(raw: unknown): ConfigOption[] {
  if (!Array.isArray(raw)) return [];
  const out: ConfigOption[] = [];
  const seenIds = new Set<string>();
  for (const entry of raw) {
    if (
      !isRecord(entry) ||
      typeof entry.id !== "string" ||
      seenIds.has(entry.id)
    ) {
      continue;
    }
    seenIds.add(entry.id);
    const name = typeof entry.name === "string" ? entry.name : entry.id;
    const description =
      typeof entry.description === "string" ? entry.description : null;
    const category = typeof entry.category === "string" ? entry.category : null;
    const type = entry.type === "boolean" ? "boolean" : "select";
    let currentValue: string | boolean;
    if (type === "boolean") {
      currentValue = entry.currentValue === true;
    } else {
      currentValue =
        typeof entry.currentValue === "string"
          ? entry.currentValue
          : typeof entry.currentValue === "number"
            ? String(entry.currentValue)
            : "";
    }
    const options = type === "select" ? normalizeChoices(entry.options) : [];
    out.push({
      id: entry.id,
      name,
      description,
      category,
      type,
      currentValue,
      options,
    });
  }
  return out;
}

/** Reads `models`/`modes` chunks from session responses (in any ACP version). */
export function readLegacyModeInfo(response: unknown): {
  modes: unknown;
  models: unknown;
} {
  if (!isRecord(response)) return { modes: null, models: null };
  return { modes: response.modes ?? null, models: response.models ?? null };
}

/** Adapts legacy `session.models` / `session.modes` into config options when configOptions is empty. */
export function configOptionsFromLegacy(response: unknown): ConfigOption[] {
  const { modes, models } = readLegacyModeInfo(response);
  const out: ConfigOption[] = [];
  if (isRecord(modes) && Array.isArray(modes.availableModes)) {
    const choices: ConfigOptionChoice[] = [];
    const seen = new Set<string>();
    for (const entry of modes.availableModes) {
      if (!isRecord(entry)) continue;
      const id =
        typeof entry.id === "string"
          ? entry.id
          : typeof entry.value === "string"
            ? entry.value
            : null;
      if (!id || seen.has(id)) continue;
      seen.add(id);
      choices.push({
        value: id,
        name: typeof entry.name === "string" ? entry.name : id,
        description:
          typeof entry.description === "string" ? entry.description : null,
        group: null,
      });
    }
    out.push({
      id: "mode",
      name: "Session Mode",
      description: null,
      category: "mode",
      type: "select",
      currentValue:
        typeof modes.currentModeId === "string" ? modes.currentModeId : "",
      options: choices,
    });
  }
  if (isRecord(models) && Array.isArray(models.availableModels)) {
    const choices: ConfigOptionChoice[] = [];
    const seen = new Set<string>();
    for (const entry of models.availableModels) {
      if (!isRecord(entry)) continue;
      const id =
        typeof entry.modelId === "string"
          ? entry.modelId
          : typeof entry.value === "string"
            ? entry.value
            : null;
      if (!id || seen.has(id)) continue;
      seen.add(id);
      choices.push({
        value: id,
        name: typeof entry.name === "string" ? entry.name : id,
        description:
          typeof entry.description === "string" ? entry.description : null,
        group: null,
      });
    }
    out.push({
      id: "model",
      name: "Model",
      description: null,
      category: "model",
      type: "select",
      currentValue:
        typeof models.currentModelId === "string" ? models.currentModelId : "",
      options: choices,
    });
  }
  return out;
}

/** Normalizes a session/options or session/new response into a config option list. */
export function normalizeCatalogResponse(response: unknown): ConfigOption[] {
  const fromOptions = isRecord(response)
    ? normalizeConfigOptions(response.configOptions)
    : [];
  if (fromOptions.length > 0) return fromOptions;
  return configOptionsFromLegacy(response);
}

export function findModelOption(options: ConfigOption[]): ConfigOption | null {
  return (
    options.find((option) => option.category === "model") ??
    options.find((option) => option.id === "model") ??
    null
  );
}

export interface CatalogSummary {
  modelOptionId: string | null;
  currentModel: string | null;
  modelCount: number;
}

export function summarizeCatalog(options: ConfigOption[]): CatalogSummary {
  const model = findModelOption(options);
  if (model?.type !== "select") {
    return {
      modelOptionId: model?.id ?? null,
      currentModel: null,
      modelCount: 0,
    };
  }
  return {
    modelOptionId: model.id,
    currentModel:
      typeof model.currentValue === "string" ? model.currentValue : null,
    modelCount: model.options.length,
  };
}

export interface StoredCatalogEntry {
  revision: number;
  updatedAt: number | null;
  failureCount: number;
  error: string | null;
  nextAttemptAt: number | null;
  authState: "ready" | "signed_out" | "unknown";
  accountLabels: string[];
  configOptions: ConfigOption[];
  agentLabel?: string | null;
  supportsLogout?: boolean;
}

interface CatalogFile {
  schemaVersion: number;
  catalogs: Partial<Record<HarnessId, StoredCatalogEntry>>;
}

function emptyFile(): CatalogFile {
  return { schemaVersion: 1, catalogs: {} };
}

export class CatalogCache {
  private path: string;
  private data: CatalogFile;
  private now: () => number;
  private inFlight = new Map<HarnessId, Promise<unknown>>();

  constructor(path: string, now: () => number = () => Date.now()) {
    this.path = path;
    this.now = now;
    this.data = emptyFile();
    this.load();
  }

  private load(): void {
    try {
      if (!existsSync(this.path)) return;
      const parsed = JSON.parse(
        readFileSync(this.path, "utf8"),
      ) as Partial<CatalogFile>;
      if (parsed && parsed.schemaVersion === 1 && parsed.catalogs) {
        this.data = { schemaVersion: 1, catalogs: parsed.catalogs };
      }
    } catch {
      this.data = emptyFile();
    }
  }

  private save(): void {
    try {
      mkdirSync(dirname(this.path), { recursive: true });
      const temp = `${this.path}.tmp-${process.pid}`;
      writeFileSync(temp, JSON.stringify(this.data, null, 2));
      renameSync(temp, this.path);
    } catch {
      // Cache persistence must never break the agent host.
    }
  }

  entry(harness: HarnessId): StoredCatalogEntry | undefined {
    return this.data.catalogs[harness];
  }

  isFresh(harness: HarnessId): boolean {
    const entry = this.entry(harness);
    if (!entry || entry.updatedAt === null) return false;
    if (entry.error) return false;
    return this.now() - entry.updatedAt < CATALOG_TTL_MS;
  }

  /** True when a previous failure's backoff window is still active. */
  backoffActive(harness: HarnessId): boolean {
    const entry = this.entry(harness);
    return Boolean(
      entry?.error &&
        entry.nextAttemptAt !== null &&
        entry.nextAttemptAt > this.now(),
    );
  }

  backoffRemainingMs(harness: HarnessId): number {
    const entry = this.entry(harness);
    if (!entry?.nextAttemptAt) return 0;
    return Math.max(0, entry.nextAttemptAt - this.now());
  }

  recordSuccess(
    harness: HarnessId,
    authState: "ready" | "signed_out" | "unknown",
    accountLabels: string[],
    configOptions: ConfigOption[],
    agentLabel?: string | null,
    supportsLogout = false,
  ): StoredCatalogEntry {
    const previous = this.entry(harness);
    const entry: StoredCatalogEntry = {
      revision: (previous?.revision ?? 0) + 1,
      updatedAt: this.now(),
      failureCount: 0,
      error: null,
      nextAttemptAt: null,
      authState,
      accountLabels,
      configOptions,
      agentLabel: agentLabel ?? previous?.agentLabel ?? null,
      supportsLogout,
    };
    this.data.catalogs[harness] = entry;
    this.save();
    return entry;
  }

  recordFailure(harness: HarnessId, message: string): StoredCatalogEntry {
    const previous = this.entry(harness);
    const failureCount = (previous?.failureCount ?? 0) + 1;
    const delay = BACKOFF_MS[Math.min(failureCount - 1, BACKOFF_MS.length - 1)];
    const entry: StoredCatalogEntry = {
      revision: previous?.revision ?? 0,
      updatedAt: previous?.updatedAt ?? null,
      failureCount,
      error: message,
      nextAttemptAt: this.now() + delay,
      authState: previous?.authState ?? "unknown",
      accountLabels: previous?.accountLabels ?? [],
      configOptions: previous?.configOptions ?? [],
      agentLabel: previous?.agentLabel ?? null,
      supportsLogout: previous?.supportsLogout ?? false,
    };
    this.data.catalogs[harness] = entry;
    this.save();
    return entry;
  }

  recordSignedOut(
    harness: HarnessId,
    accountLabels: string[],
  ): StoredCatalogEntry {
    const previous = this.entry(harness);
    const entry: StoredCatalogEntry = {
      revision: previous?.revision ?? 0,
      updatedAt: this.now(),
      failureCount: 0,
      error: null,
      nextAttemptAt: null,
      authState: "signed_out",
      accountLabels,
      configOptions: previous?.configOptions ?? [],
      agentLabel: previous?.agentLabel ?? null,
      supportsLogout: previous?.supportsLogout ?? false,
    };
    this.data.catalogs[harness] = entry;
    this.save();
    return entry;
  }

  /** Clears error/backoff state before a manual refresh. */
  clearError(harness: HarnessId): void {
    const entry = this.entry(harness);
    if (!entry) return;
    entry.error = null;
    entry.nextAttemptAt = null;
    entry.failureCount = 0;
    this.save();
  }

  setAuthState(
    harness: HarnessId,
    authState: StoredCatalogEntry["authState"],
  ): void {
    const entry = this.entry(harness);
    if (!entry) return;
    entry.authState = authState;
    this.save();
  }

  toCatalog(harness: HarnessId, fromCache: boolean): ModelCatalog {
    const entry = this.entry(harness);
    if (!entry) {
      return {
        harness,
        revision: 0,
        updatedAt: null,
        error: null,
        failureCount: 0,
        nextRetryAt: null,
        configOptions: [],
        modelOptionId: null,
        currentModel: null,
        modelCount: 0,
        fromCache: false,
      };
    }
    const summary = summarizeCatalog(entry.configOptions);
    return {
      harness,
      revision: entry.revision,
      updatedAt: entry.updatedAt
        ? new Date(entry.updatedAt).toISOString()
        : null,
      error: entry.error,
      failureCount: entry.failureCount,
      nextRetryAt: entry.nextAttemptAt
        ? new Date(entry.nextAttemptAt).toISOString()
        : null,
      configOptions: entry.configOptions,
      modelOptionId: summary.modelOptionId,
      currentModel: summary.currentModel,
      modelCount: summary.modelCount,
      fromCache,
    };
  }

  /** Serializes probes per harness: concurrent callers share one in-flight promise. */
  async runSerialized<T>(
    harness: HarnessId,
    task: () => Promise<T>,
  ): Promise<T> {
    const existing = this.inFlight.get(harness) as Promise<T> | undefined;
    if (existing) return existing;
    const promise = task().finally(() => {
      this.inFlight.delete(harness);
    });
    this.inFlight.set(harness, promise);
    return promise;
  }

  clearAll(): void {
    this.data = emptyFile();
    this.save();
  }
}
