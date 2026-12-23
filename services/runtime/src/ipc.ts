//! Shared framing for the stdio JSON-RPC 2.0 protocol between Framekit and its runtime sidecars.
//!
//! Phase 0 pins the wire basics; Phase 2 adds the typed request/event maps and supervisor client.

export const BRIDGE_PROTOCOL_VERSION = 1;

export type RequestId = number;

export interface RpcRequest {
  jsonrpc: "2.0";
  id: RequestId;
  method: string;
  params?: unknown;
}

export interface RpcNotification {
  jsonrpc: "2.0";
  method: string;
  params?: unknown;
}

export interface RpcSuccess {
  jsonrpc: "2.0";
  id: RequestId;
  result: unknown;
}

export interface RpcError {
  jsonrpc: "2.0";
  id: RequestId;
  error: { code: number; message: string; data?: unknown };
}

export type RpcMessage = RpcRequest | RpcNotification | RpcSuccess | RpcError;

/** Encode one JSON-RPC message as a single newline-delimited JSON line. */
export function encodeLine(message: RpcMessage): string {
  return `${JSON.stringify(message)}\n`;
}

/** Parse a newline-delimited JSON line, rejecting non-object messages. */
export function decodeLine(line: string): RpcMessage {
  const parsed: unknown = JSON.parse(line);
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    throw new Error("IPC message must be a JSON object");
  }
  if ((parsed as { jsonrpc?: unknown }).jsonrpc !== "2.0") {
    throw new Error("IPC message must use JSON-RPC 2.0");
  }
  return parsed as RpcMessage;
}

/** Standard application error codes used by sidecars. */
export const ErrorCode = {
  ParseError: -32700,
  InvalidRequest: -32600,
  MethodNotFound: -32601,
  InvalidParams: -32602,
  InternalError: -32603,
  NotImplemented: -32000,
  ComponentMissing: -32010,
  NotInstalled: -32011,
  Cancelled: -32012,
  RenderFailed: -32020,
  InvalidProject: -32021,
  AgentAuthRequired: -32030,
  AgentSpawnFailed: -32031,
  AgentSessionFailed: -32032,
  AgentRejected: -32033,
} as const;
