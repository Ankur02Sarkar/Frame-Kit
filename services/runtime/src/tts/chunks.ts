// Deterministic script chunking under Kokoro's 510-token context limit. Conservative limits keep
// each chunk safely under the cap without needing the model tokenizer during chunking.

import { MAX_SCRIPT_CHARS } from "./catalog.ts";

export const MAX_CHUNK_CHARS = 600;
export const MAX_CHUNK_WORDS = 120;

export interface ChunkOptions {
  maxChars?: number;
  maxWords?: number;
}

function countWords(text: string): number {
  const matches = text.trim().match(/\S+/g);
  return matches ? matches.length : 0;
}

function splitLongSpan(
  span: string,
  maxChars: number,
  maxWords: number,
): string[] {
  const words = span.trim().split(/\s+/).filter(Boolean);
  const out: string[] = [];
  let current: string[] = [];
  for (const word of words) {
    const candidate = [...current, word].join(" ");
    if (
      current.length > 0 &&
      (candidate.length > maxChars || current.length + 1 > maxWords)
    ) {
      out.push(current.join(" "));
      current = [];
    }
    if (word.length > maxChars) {
      // Extremely long single token: hard-split by characters.
      for (let index = 0; index < word.length; index += maxChars) {
        out.push(word.slice(index, index + maxChars));
      }
      continue;
    }
    current.push(word);
  }
  if (current.length > 0) out.push(current.join(" "));
  return out;
}

/** Splits text into paragraphs/sentences, then packs sentences into chunks under the limits. */
export function chunkScript(
  text: string,
  options: ChunkOptions = {},
): string[] {
  const maxChars = options.maxChars ?? MAX_CHUNK_CHARS;
  const maxWords = options.maxWords ?? MAX_CHUNK_WORDS;
  const normalized = text.replace(/\r\n?/g, "\n").trim();
  if (!normalized) return [];
  const paragraphs = normalized
    .split(/\n{2,}/)
    .map((part) => part.trim())
    .filter(Boolean);

  // Split each paragraph into sentence-like pieces.
  const pieces: string[] = [];
  for (const paragraph of paragraphs) {
    const sentences: string[] = [];
    let buffer = "";
    const boundary = /[.!?…]+["')\]]*\s+|\n+/g;
    let last = 0;
    let match = boundary.exec(paragraph);
    while (match !== null) {
      const end = match.index + match[0].length;
      const candidate = paragraph.slice(last, end).trim();
      if (candidate) sentences.push(candidate);
      last = end;
      match = boundary.exec(paragraph);
    }
    const tail = paragraph.slice(last).trim();
    if (tail) sentences.push(tail);
    for (const sentence of sentences.length > 0 ? sentences : [paragraph]) {
      if (sentence.length > maxChars || countWords(sentence) > maxWords) {
        buffer && pieces.push(buffer);
        buffer = "";
        for (const piece of splitLongSpan(sentence, maxChars, maxWords)) {
          pieces.push(piece);
        }
      } else {
        pieces.push(sentence);
      }
    }
    if (buffer.trim()) pieces.push(buffer.trim());
  }

  // Pack pieces greedily, keeping paragraph breaks when packing would be unnatural? Sentence
  // packing is sufficient for natural pauses between chunks.
  const chunks: string[] = [];
  let current = "";
  const fits = (candidate: string) =>
    candidate.length <= maxChars && countWords(candidate) <= maxWords;
  for (const piece of pieces) {
    const cleaned = piece.trim();
    if (!cleaned) continue;
    if (!current) {
      current = cleaned;
      continue;
    }
    const candidate = `${current} ${cleaned}`;
    if (fits(candidate)) {
      current = candidate;
    } else {
      chunks.push(current);
      current = cleaned;
    }
  }
  if (current) chunks.push(current);
  return chunks;
}

export function validateScript(text: unknown): string {
  if (typeof text !== "string") {
    throw new Error("text must be a string");
  }
  const trimmed = text.trim();
  if (!trimmed) {
    throw new Error("script is empty — enter the words to speak");
  }
  if (trimmed.length > MAX_SCRIPT_CHARS) {
    throw new Error(`script is too long (max ${MAX_SCRIPT_CHARS} characters)`);
  }
  return trimmed;
}
