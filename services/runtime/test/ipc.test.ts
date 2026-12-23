import assert from "node:assert/strict";
import { test } from "node:test";

import {
  BRIDGE_PROTOCOL_VERSION,
  decodeLine,
  ErrorCode,
  encodeLine,
} from "../src/ipc.ts";

test("BRIDGE_PROTOCOL_VERSION is pinned to 1", () => {
  assert.equal(BRIDGE_PROTOCOL_VERSION, 1);
});

test("encodeLine produces one newline-delimited JSON-RPC request", () => {
  const line = encodeLine({
    jsonrpc: "2.0",
    id: 1,
    method: "initialize",
    params: { v: 1 },
  });
  assert.equal(line.endsWith("\n"), true);
  assert.equal(line.split("\n").length, 2);
  assert.deepEqual(JSON.parse(line), {
    jsonrpc: "2.0",
    id: 1,
    method: "initialize",
    params: { v: 1 },
  });
});

test("decodeLine round-trips notifications and rejects non JSON-RPC objects", () => {
  const message = {
    jsonrpc: "2.0" as const,
    method: "session/update",
    params: { text: "hi" },
  };
  assert.deepEqual(decodeLine(encodeLine(message)), message);
  assert.throws(() => decodeLine('{"hello":"world"}'), /JSON-RPC 2.0/);
  assert.throws(() => decodeLine("[]"), /JSON object/);
  assert.throws(() => decodeLine("not json"), SyntaxError);
});

test("standard error codes keep stable numeric values", () => {
  assert.equal(ErrorCode.ParseError, -32700);
  assert.equal(ErrorCode.InvalidRequest, -32600);
  assert.equal(ErrorCode.MethodNotFound, -32601);
  assert.equal(ErrorCode.InvalidParams, -32602);
  assert.equal(ErrorCode.InternalError, -32603);
  assert.equal(ErrorCode.Cancelled, -32012);
});
