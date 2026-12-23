// Shared DTO types for the agent-host sidecar and its Rust supervisor.

export type HarnessId = "opencode" | "claude" | "antigravity" | "codex";

export type HarnessState =
  "ready" | "signed_out" | "outdated" | "missing" | "checking" | "error";

export interface HarnessCard {
  id: HarnessId;
  name: string;
  description: string;
  state: HarnessState;
  installed: boolean;
  path: string | null;
  version: string | null;
  minimumVersion: string;
  testedVersion: string;
  installCommand: string;
  updateCommand: string;
  signInCommand: string | null;
  docsUrl: string;
  canSignIn: boolean;
  canLocate: boolean;
  canLogout: boolean;
  statusMessage: string;
  authState: string | null;
  accountLabels: string[];
  modelCount: number;
  currentModel: string | null;
  catalogUpdatedAt: string | null;
  catalogRevision: number;
  catalogError: string | null;
  nextRetryAt: string | null;
  searchedPaths: string[];
  diagnostics: string[];
  lastError: string | null;
  signInActive: boolean;
}

export interface ConfigOptionChoice {
  value: string;
  name: string;
  description?: string | null;
  group?: string | null;
}

export interface ConfigOption {
  id: string;
  name: string;
  description?: string | null;
  category?: string | null;
  type: "select" | "boolean";
  currentValue: string | boolean;
  options: ConfigOptionChoice[];
}

export interface ModelCatalog {
  harness: HarnessId;
  revision: number;
  updatedAt: string | null;
  error: string | null;
  failureCount: number;
  nextRetryAt: string | null;
  configOptions: ConfigOption[];
  modelOptionId: string | null;
  currentModel: string | null;
  modelCount: number;
  fromCache: boolean;
}

export interface DetectedHarness {
  harness: HarnessId;
  path: string;
  version: string;
  searchedPaths: string[];
  fromOverride: boolean;
}

export interface AttachmentRequest {
  kind: "image" | "file" | "url";
  /** Relative path inside the project (e.g. references/foo.png) or absolute path to copy. */
  path?: string;
  url?: string;
  name?: string;
  mimeType?: string;
}

export interface NormalizedEvent {
  type: string;
  [key: string]: unknown;
}

export interface PermissionRequestDto {
  permissionId: string;
  sessionId: string;
  toolCall: {
    toolCallId: string;
    title: string;
    kind: string | null;
    status: string | null;
    rawInput?: unknown;
  };
  options: Array<{
    optionId: string;
    name: string;
    kind: string;
  }>;
}

export interface SignInInfo {
  harness: HarnessId;
  argv: string[];
  env: Record<string, string>;
  displayCommand: string;
  mode: "terminal" | "adapter-terminal-auth" | "guidance";
  scriptPath?: string;
}
