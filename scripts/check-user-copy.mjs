#!/usr/bin/env node
// Guards user-facing copy against internal engine names, phase/development language and hype.
// Scope: desktop views + template display metadata/design briefs, website source + README,
// app/runtime READMEs, and contributor docs. Legal notices, ADRs and historical snapshots keep
// real attribution/history and are excluded.

import { readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

const ENGINE_RULES = [
  { name: "engine name", test: (text) => /hyperframes?/i.test(text) },
];
const PHASE_RULES = [
  { name: "Phase N", test: (text) => /\bphase\s+\d+[a-z]?\b/i.test(text) },
  { name: "next phases", test: (text) => /\bnext\s+phases?\b/i.test(text) },
  {
    name: "arrives/coming in phase",
    test: (text) => /\b(?:arrives?|arriving|coming)\s+in\s+phase\b/i.test(text),
  },
];
const SLOP_RULES = [
  { name: "hype word", test: (text) => /\brevolutionary\b/i.test(text) },
  { name: "hype word", test: (text) => /\bseamless(?:ly)?\b/i.test(text) },
  { name: "hype word", test: (text) => /\beffortless(?:ly)?\b/i.test(text) },
  { name: "hype word", test: (text) => /\bunleash\b/i.test(text) },
  { name: "hype word", test: (text) => /\bsupercharge\b/i.test(text) },
  { name: "hype word", test: (text) => /\bcutting[- ]edge\b/i.test(text) },
  {
    name: "hype word",
    test: (text) => /\bgame[- ]chang(?:er|ing)\b/i.test(text),
  },
  { name: "hype word", test: (text) => /\bworld[- ]class\b/i.test(text) },
  { name: "hype word", test: (text) => /\bAI[- ]powered\b/i.test(text) },
  { name: "hype phrase", test: (text) => /makes it real/i.test(text) },
  { name: "hype phrase", test: (text) => /bring the agent/i.test(text) },
  { name: "hype phrase", test: (text) => /ready when you are/i.test(text) },
  { name: "hype phrase", test: (text) => /no mockups/i.test(text) },
];
const FULL_RULES = [...ENGINE_RULES, ...PHASE_RULES, ...SLOP_RULES];
const DOC_RULES = [...PHASE_RULES, ...SLOP_RULES];
const JS_RULES = [...FULL_RULES];

const ALLOWED_TEMPLATE_KEYS = new Set([
  "$schema",
  "schemaVersion",
  "id",
  "version",
  "license",
  "source",
  "cover",
  "preview",
  "requiredSkills",
  "accept",
]);

function* walkFiles(dir, extensions) {
  let entries = [];
  try {
    entries = readdirSync(dir);
  } catch {
    return;
  }
  for (const entry of entries) {
    const path = join(dir, entry);
    const info = statSync(path);
    if (info.isDirectory()) yield* walkFiles(path, extensions);
    else if (extensions.some((extension) => path.endsWith(extension)))
      yield path;
  }
}

/**
 * Extracts Rust string literal contents (normal and raw strings), skipping comments and chars.
 * Returns [{ text, line, column }] with 1-based line/column of the literal start.
 */
export function rustStringLiterals(source) {
  const literals = [];
  let i = 0;
  let line = 1;
  let column = 1;
  const advance = (count = 1) => {
    for (let n = 0; n < count; n += 1) {
      if (source[i + n] === "\n") {
        line += 1;
        column = 1;
      } else {
        column += 1;
      }
    }
    i += count;
  };
  while (i < source.length) {
    const ch = source[i];
    const next = source[i + 1];
    if (ch === "/" && next === "/") {
      while (i < source.length && source[i] !== "\n") advance();
      continue;
    }
    if (ch === "/" && next === "*") {
      advance(2);
      let depth = 1;
      while (i < source.length && depth > 0) {
        if (source[i] === "/" && source[i + 1] === "*") {
          depth += 1;
          advance(2);
        } else if (source[i] === "*" && source[i + 1] === "/") {
          depth -= 1;
          advance(2);
        } else {
          advance();
        }
      }
      continue;
    }
    if (ch === "'") {
      if (source[i + 1] === "\\") {
        advance(2);
        while (i < source.length && source[i] !== "'") advance();
        if (source[i] === "'") advance();
        continue;
      }
      if (source[i + 2] === "'") {
        advance(3);
        continue;
      }
      advance();
      continue;
    }
    if (ch === "r" && (next === '"' || next === "#")) {
      let hashes = 0;
      let j = i + 1;
      while (source[j] === "#") {
        hashes += 1;
        j += 1;
      }
      if (source[j] === '"') {
        const startLine = line;
        const startColumn = column;
        advance(j - i + 1);
        let content = "";
        while (i < source.length) {
          if (source[i] === '"') {
            let closeHashes = 0;
            while (
              closeHashes < hashes &&
              source[i + 1 + closeHashes] === "#"
            ) {
              closeHashes += 1;
            }
            if (closeHashes === hashes) {
              literals.push({
                text: content,
                line: startLine,
                column: startColumn,
              });
              advance(1 + hashes);
              break;
            }
          }
          content += source[i];
          advance();
        }
        continue;
      }
    }
    if (ch === '"') {
      const startLine = line;
      const startColumn = column;
      advance();
      let content = "";
      while (i < source.length && source[i] !== '"') {
        if (source[i] === "\\") {
          const escaped = source[i + 1];
          content +=
            escaped === "n"
              ? "\n"
              : escaped === "t"
                ? "\t"
                : escaped === "r"
                  ? "\r"
                  : (escaped ?? "");
          advance(2);
          continue;
        }
        content += source[i];
        advance();
      }
      if (source[i] === '"') advance();
      literals.push({
        text: content,
        line: startLine,
        column: startColumn,
      });
      continue;
    }
    advance();
  }
  return literals;
}

function finding(file, line, rule, text, extra = {}) {
  return {
    file: relative(root, file),
    line,
    rule,
    text: text.replace(/\s+/g, " ").trim().slice(0, 160),
    ...extra,
  };
}

function scanTextLines(file, rules, findings) {
  const lines = readFileSync(file, "utf8").split("\n");
  lines.forEach((line, index) => {
    for (const rule of rules) {
      if (rule.test(line)) {
        findings.push(finding(file, index + 1, rule.name, line));
      }
    }
  });
}

function scanTemplateJson(file) {
  const findings = [];
  const data = JSON.parse(readFileSync(file, "utf8"));
  const visit = (value, keyPath) => {
    if (typeof value === "string") {
      for (const rule of FULL_RULES) {
        if (rule.test(value)) {
          findings.push(
            finding(file, undefined, rule.name, value, { location: keyPath }),
          );
        }
      }
    } else if (Array.isArray(value)) {
      for (const [index, item] of value.entries())
        visit(item, `${keyPath}[${index}]`);
    } else if (value && typeof value === "object") {
      for (const [key, child] of Object.entries(value)) {
        if (ALLOWED_TEMPLATE_KEYS.has(key)) continue;
        visit(child, `${keyPath}.${key}`);
      }
    }
  };
  visit(data, "");
  return findings;
}

export function collectFindings() {
  const findings = [];

  // 1. Desktop view string literals.
  for (const file of walkFiles(join(root, "apps/desktop/src/views"), [".rs"])) {
    const source = readFileSync(file, "utf8");
    for (const literal of rustStringLiterals(source)) {
      for (const rule of FULL_RULES) {
        if (rule.test(literal.text)) {
          findings.push(
            finding(file, literal.line, rule.name, literal.text, {
              column: literal.column,
            }),
          );
        }
      }
    }
  }

  // 2. Template display metadata and design briefs.
  const templatesDir = join(root, "apps/desktop/resources/templates");
  for (const entry of readdirSync(templatesDir)) {
    const dir = join(templatesDir, entry);
    if (!statSync(dir).isDirectory()) continue;
    const manifest = join(dir, "template.json");
    try {
      findings.push(...scanTemplateJson(manifest));
    } catch {
      // Missing manifests are validated by the templates tests.
    }
    const design = join(dir, "design.md");
    try {
      scanTextLines(design, FULL_RULES, findings);
    } catch {
      // design.md is optional in test fixtures.
    }
  }

  // 3. Website source (excluding generated notices/tokens and tests with guard literals).
  const webApp = join(root, "apps/web/app");
  for (const file of walkFiles(webApp, [".ts", ".tsx", ".css"])) {
    const rel = relative(root, file);
    if (rel.startsWith("apps/web/app/data/generated/")) continue;
    if (rel === "apps/web/app/generated/tokens.css") continue;
    if (rel.endsWith(".css")) continue;
    // JSX text and string literals: scan the source directly; comments in views are copy too.
    scanTextLines(file, JS_RULES, findings);
  }

  // 4. READMEs (user/developer facing, no engine names or phases).
  for (const file of [
    "README.md",
    "apps/web/README.md",
    "apps/api/README.md",
    "services/runtime/README.md",
  ]) {
    try {
      scanTextLines(join(root, file), FULL_RULES, findings);
    } catch {
      // Optional README.
    }
  }

  // 5. Contributor docs: phase + hype rules; technical tool names allowed.
  const docsDir = join(root, "docs");
  for (const entry of readdirSync(docsDir)) {
    const path = join(docsDir, entry);
    if (!statSync(path).isFile() || !path.endsWith(".md")) continue;
    if (entry === "licenses.md") continue;
    scanTextLines(path, DOC_RULES, findings);
  }

  return findings;
}

if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  const findings = collectFindings();
  if (findings.length > 0) {
    for (const item of findings) {
      const pos = `${item.file}${item.line ? `:${item.line}` : ""}${item.column ? `:${item.column}` : ""}${item.location ? ` (${item.location})` : ""}`;
      console.error(`${pos}  [${item.rule}] ${item.text}`);
    }
    console.error(`user copy check failed: ${findings.length} violation(s)`);
    process.exit(1);
  }
  console.log("user copy ok");
}
