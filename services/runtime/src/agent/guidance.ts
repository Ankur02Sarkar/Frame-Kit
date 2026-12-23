// Phase 3 session guidance. Phase 4 replaces/extends this with the skills catalogue and
// mandatory HyperFrames instructions; this file is intentionally simple and data-driven.

import { existsSync, readFileSync } from "node:fs";

export const FALLBACK_GUIDANCE = `You are working inside a Framekit project folder.

- Read AGENTS.md and design.md before editing. They describe the composition and house style.
- Keep all edits inside this project folder unless the user explicitly asks otherwise.
- Ask before running expensive renders/exports or destructive commands.
- HyperFrames skills and local CLI commands are installed in Framekit Phase 4; until then follow AGENTS.md.`;

export function loadGuidance(path?: string): string {
  if (path && existsSync(path)) {
    try {
      const text = readFileSync(path, "utf8").trim();
      if (text) return text;
    } catch {
      // fall through to fallback
    }
  }
  return FALLBACK_GUIDANCE;
}

export function wrapGuidance(text: string): string {
  return `<framekit_instructions>\n${text}\n</framekit_instructions>`;
}
