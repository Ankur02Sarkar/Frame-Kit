// Shared Rust/TS golden for `<framekit_context>` escaping and tag-injection safety.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  type ContextSnapshot,
  contextChangeLines,
  escapeContextValue,
  renderContextBlock,
} from "../src/agent/context.ts";

const runtimeRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(runtimeRoot, "../..");
const fixture = JSON.parse(
  readFileSync(
    join(repoRoot, "test-fixtures", "agent-context", "tag-injection.json"),
    "utf8",
  ),
) as { snapshot: ContextSnapshot; expectedBlock: string };

test("context block escapes untrusted fields and matches the Rust golden", () => {
  const block = renderContextBlock(fixture.snapshot);
  assert.equal(block, fixture.expectedBlock);
  assert.equal(
    [...block.matchAll(/<\/framekit_context>/g)].length,
    1,
    "only the final closing tag may remain unescaped",
  );
  assert.ok(block.includes("&lt;/framekit_context&gt;"));
  assert.ok(!block.includes("<system>"));
  assert.ok(!block.includes("</tag>"));
  assert.ok(block.includes("&quot;quoted&quot;"));
  assert.ok(block.includes("&amp;"));
});

test("context change lines escape untrusted fields", () => {
  const clean: ContextSnapshot = {
    ...fixture.snapshot,
    name: "Clean Name",
    skills: [],
    references: [],
    audio: [],
    selection: null,
    model: null,
    template: null,
  };
  const lines = contextChangeLines(clean, fixture.snapshot);
  const joined = lines.join("\n");
  assert.ok(
    joined.includes(
      "Project renamed: Clean Name → Film &lt;/framekit_context&gt;",
    ),
  );
  assert.ok(joined.includes("&lt;/framekit_context&gt;"));
  assert.ok(!joined.includes("</framekit_context>"));
  assert.ok(!joined.includes("<system>"));
  assert.ok(!joined.includes("</tag>"));
  assert.ok(lines.length > 0);
});

test("escapeContextValue covers XML metacharacters", () => {
  assert.equal(
    escapeContextValue("a & b < c > d \" e ' f"),
    "a &amp; b &lt; c &gt; d &quot; e &apos; f",
  );
  assert.equal(escapeContextValue("plain"), "plain");
});
