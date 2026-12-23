//! Framekit runtime entry points.
//!
//! Phase 0 exports the shared protocol constants and documents the sidecars to be built:
//! - `agent-host`: ACP client for user-installed coding agent harnesses (Phase 3).
//! - `media-host`: HyperFrames project validation, preview/export render queue and look frames (Phase 2).
//! - `tts-host`: local Kokoro-82M ONNX synthesis and voice metadata (Phase 6).
//! - `framekit` CLI: agent-facing skill, HyperFrames, look, render, tts and project commands (Phase 4+).

export {
  BRIDGE_PROTOCOL_VERSION,
  decodeLine,
  ErrorCode,
  encodeLine,
} from "./ipc.ts";

export const RUNTIME_NAME = "@framekit/runtime";
export const RUNTIME_PHASE = 0;
