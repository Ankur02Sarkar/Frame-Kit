// Phase 8a runtime tests: structured timeline selection parsing, rendering and change notes.

import assert from "node:assert/strict";
import test from "node:test";

import {
  contextChangeLines,
  parseAgentContext,
  renderContextBlock,
  selectionSummary,
} from "../src/agent/context.ts";

const base = {
  projectId: "p1",
  name: "Film",
  aspect: "16:9",
  width: 1920,
  height: 1080,
  fps: 24,
  duration: 2,
  skills: [],
  tts: { installed: false, status: "not installed" },
  references: [],
  audio: [],
  selection: null as unknown,
  model: null,
};

test("structured clip selection parses, renders and produces change notes", () => {
  const first = parseAgentContext({
    version: 1,
    fingerprint: "a",
    snapshot: base,
    block: "<framekit_context></framekit_context>",
  });
  assert.ok(first);
  assert.equal(first.snapshot.selection, null);
  assert.match(renderContextBlock(first.snapshot), /Timeline selection: none/);

  const selection = {
    kind: "clip",
    clipId: "title",
    label: "Title",
    clipKind: "element",
    trackIndex: 0,
    start: 0,
    duration: 2,
    end: 2,
    sourceIn: 0,
    src: "assets/title.png",
    selector: "#title",
    hfId: "hero-title",
    playheadSeconds: 0.5,
    playheadFrame: 12,
    timecode: "00:00.50",
  };
  const selected = parseAgentContext({
    version: 1,
    fingerprint: "b",
    snapshot: { ...base, selection },
    block: "<framekit_context></framekit_context>",
  });
  assert.ok(selected);
  const parsed = selected.snapshot.selection;
  assert.ok(parsed && typeof parsed === "object");
  assert.equal(parsed.clipId, "title");
  assert.equal(parsed.selector, "#title");
  assert.equal(parsed.hfId, "hero-title");
  assert.equal(parsed.playheadFrame, 12);
  const expected =
    'clip title "Title" (element, track 1, 0–2 s, file assets/title.png, selector #title, data-hf-id hero-title); playhead 00:00.50 (0.5 s, frame 12)';
  assert.equal(selectionSummary(parsed), expected);
  const block = renderContextBlock(selected.snapshot);
  assert.match(block, /Timeline selection: clip title/);
  assert.match(block, /selector #title/);
  assert.match(block, /data-hf-id hero-title/);
  const lines = contextChangeLines(first.snapshot, selected.snapshot);
  assert.ok(
    lines.some((line) =>
      line.startsWith("Timeline selection: none → clip title"),
    ),
    lines.join("\n"),
  );
  const cleared = parseAgentContext({
    version: 1,
    fingerprint: "c",
    snapshot: { ...base, selection: null },
    block: "<framekit_context></framekit_context>",
  });
  assert.ok(cleared);
  const clearLines = contextChangeLines(selected.snapshot, cleared.snapshot);
  assert.ok(
    clearLines.some(
      (line) =>
        line.startsWith("Timeline selection: clip title") &&
        line.endsWith("→ none"),
    ),
    clearLines.join("\n"),
  );
});

test("timecode selection and legacy string selection remain parseable", () => {
  const timecode = parseAgentContext({
    version: 1,
    fingerprint: "t",
    snapshot: {
      ...base,
      selection: {
        kind: "timecode",
        playheadSeconds: 1.25,
        playheadFrame: 30,
        timecode: "00:01.25",
      },
    },
    block: "<framekit_context></framekit_context>",
  });
  assert.ok(timecode);
  assert.equal(
    selectionSummary(timecode.snapshot.selection),
    "timecode playhead 00:01.25 (1.25 s, frame 30)",
  );
  assert.match(
    renderContextBlock(timecode.snapshot),
    /Timeline selection: timecode playhead 00:01\.25/,
  );
  const legacy = parseAgentContext({
    version: 1,
    fingerprint: "l",
    snapshot: { ...base, selection: "clip-title 0.0–2.0s" },
    block: "<framekit_context></framekit_context>",
  });
  assert.ok(legacy);
  assert.equal(legacy.snapshot.selection, "clip-title 0.0–2.0s");
  assert.match(
    renderContextBlock(legacy.snapshot),
    /Timeline selection: clip-title 0\.0–2\.0s/,
  );
});
