#!/usr/bin/env node
// Guards user-facing desktop copy against internal engine names and phase/development language.
// Scope: desktop view string literals, template display metadata and template design briefs.
// Legal notices, vendored skills/prompts, tests, contributor docs, historical snapshots and the
// website (handled by its own copy pass) are intentionally outside this check.

import { readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

const BANNED = [
  { name: "HyperFrames", test: (text) => /hyperframes/i.test(text) },
  { name: "Phase N", test: (text) => /\bphase\s+\d+[a-z]?\b/i.test(text) },
  { name: "next phases", test: (text) => /\bnext\s+phases?\b/i.test(text) },
  {
    name: "arrives/coming in phase",
    test: (text) => /\b(?:arrives?|arriving|coming)\s+in\s+phase\b/i.test(text),
  },
];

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

function* walkFiles(dir) {
  for (const entry of readdirSync(dir)) {
    const path = join(dir, entry);
    const info = statSync(path);
    if (info.isDirectory()) yield* walkFiles(path);
    else if (path.endsWith(".rs")) yield path;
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
      // Char literal ('a', '\n') vs lifetime ('a). Skip only char literals.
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
      literals.push({ text: content, line: startLine, column: startColumn });
      continue;
    }
    advance();
  }
  return literals;
}

function scanTemplateJson(file) {
  const findings = [];
  const data = JSON.parse(readFileSync(file, "utf8"));
  const visit = (value, keyPath) => {
    if (typeof value === "string") {
      checkText(file, JSON.stringify(value), value, findings, `$${keyPath}`);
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

function checkText(file, raw, text, findings, location = "") {
  for (const banned of BANNED) {
    if (banned.test(text)) {
      const line =
        typeof raw === "string" && raw.includes("\n")
          ? raw.split("\n").findIndex((part) => banned.test(part)) + 1
          : undefined;
      findings.push({
        file: relative(root, file),
        line,
        location,
        rule: banned.name,
        text: text.replace(/\s+/g, " ").slice(0, 160),
      });
    }
  }
}

export function collectFindings() {
  const findings = [];
  for (const file of walkFiles(join(root, "apps/desktop/src/views"))) {
    const source = readFileSync(file, "utf8");
    for (const literal of rustStringLiterals(source)) {
      for (const banned of BANNED) {
        if (banned.test(literal.text)) {
          findings.push({
            file: relative(root, file),
            line: literal.line,
            column: literal.column,
            rule: banned.name,
            text: literal.text.replace(/\s+/g, " ").slice(0, 160),
          });
        }
      }
    }
  }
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
      const text = readFileSync(design, "utf8");
      const lines = text.split("\n");
      for (const banned of BANNED) {
        lines.forEach((line, index) => {
          if (banned.test(line)) {
            findings.push({
              file: relative(root, design),
              line: index + 1,
              rule: banned.name,
              text: line.trim().slice(0, 160),
            });
          }
        });
      }
    } catch {
      // Only template.json is required; design.md is optional.
    }
  }
  return findings;
}

if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  const findings = collectFindings();
  if (findings.length > 0) {
    for (const finding of findings) {
      const pos = `${finding.file}${finding.line ? `:${finding.line}` : ""}${finding.column ? `:${finding.column}` : ""}`;
      console.error(`${pos}  [${finding.rule}] ${finding.text}`);
    }
    console.error(`user copy check failed: ${findings.length} violation(s)`);
    process.exit(1);
  }
  console.log("user copy ok");
}
