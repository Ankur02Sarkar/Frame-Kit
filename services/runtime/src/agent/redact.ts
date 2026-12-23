// Redaction helpers for stderr tails, diagnostics and logs.

const EMAIL = /\b[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}\b/gi;
const BEARER =
  /\b(bearer|token|api[_-]?key|secret|password)\s*[:=]?\s*[A-Za-z0-9._~+/-]{8,}/gi;
const LONG_KEY =
  /\b(sk-[A-Za-z0-9_-]{12,}|gh[pousr]_[A-Za-z0-9]{12,}|xox[abprs]-[A-Za-z0-9-]{10,})\b/g;

export function redactText(input: string): string {
  return input
    .replace(EMAIL, "[redacted-email]")
    .replace(BEARER, (_match, key: string) => `${key} [redacted]`)
    .replace(LONG_KEY, "[redacted-token]");
}

export function redactUnknown(value: unknown): unknown {
  if (typeof value === "string") return redactText(value);
  if (Array.isArray(value)) return value.map(redactUnknown);
  if (value && typeof value === "object") {
    const out: Record<string, unknown> = {};
    for (const [key, entry] of Object.entries(
      value as Record<string, unknown>,
    )) {
      if (/token|secret|password|apiKey|api_key|authorization/i.test(key)) {
        out[key] = "[redacted]";
      } else {
        out[key] = redactUnknown(entry);
      }
    }
    return out;
  }
  return value;
}

export function tailText(text: string, max = 4000): string {
  return text.length <= max ? text : text.slice(text.length - max);
}
