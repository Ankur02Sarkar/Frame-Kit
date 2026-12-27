import type { ReactNode } from "react";

function renderInline(text: string, keyPrefix: string): ReactNode[] {
  const parts: ReactNode[] = [];
  const pattern = /(\*\*[^*]+\*\*|`[^`]+`|\[[^\]]+\]\(https:\/\/[^)\s]+\))/g;
  let lastIndex = 0;
  let index = 0;
  while (true) {
    const match = pattern.exec(text);
    if (!match) break;
    if (match.index > lastIndex) {
      parts.push(text.slice(lastIndex, match.index));
    }
    const token = match[0];
    const key = `${keyPrefix}-${index}`;
    if (token.startsWith("**") && token.endsWith("**")) {
      parts.push(<strong key={key}>{token.slice(2, -2)}</strong>);
    } else if (token.startsWith("`") && token.endsWith("`")) {
      parts.push(<code key={key}>{token.slice(1, -1)}</code>);
    } else {
      const linkMatch = /^\[([^\]]+)\]\((https:\/\/[^)\s]+)\)$/.exec(token);
      if (linkMatch) {
        parts.push(
          <a
            key={key}
            href={linkMatch[2]}
            target="_blank"
            rel="noreferrer noopener"
          >
            {linkMatch[1]}
          </a>,
        );
      } else {
        parts.push(token);
      }
    }
    lastIndex = match.index + token.length;
    index += 1;
  }
  if (lastIndex < text.length) parts.push(text.slice(lastIndex));
  return parts;
}

/** Safe, dependency-free renderer for release notes (headings, lists, code, paragraphs). */
export function ReleaseNotes({ notes }: { notes: string }) {
  const lines = notes.replace(/\r\n/g, "\n").split("\n");
  const blocks: ReactNode[] = [];
  let index = 0;
  let key = 0;
  while (index < lines.length) {
    const line = lines[index] ?? "";
    const trimmed = line.trim();
    if (!trimmed) {
      index += 1;
      continue;
    }
    if (trimmed.startsWith("```")) {
      const codeLines: string[] = [];
      index += 1;
      while (
        index < lines.length &&
        !(lines[index] ?? "").trim().startsWith("```")
      ) {
        codeLines.push(lines[index] ?? "");
        index += 1;
      }
      index += 1;
      blocks.push(
        <pre key={`code-${key++}`}>
          <code>{codeLines.join("\n")}</code>
        </pre>,
      );
      continue;
    }
    if (trimmed.startsWith("### ")) {
      blocks.push(
        <h3 key={`h3-${key++}`}>
          {renderInline(trimmed.slice(4), `i${key}`)}
        </h3>,
      );
      index += 1;
      continue;
    }
    if (trimmed.startsWith("## ")) {
      blocks.push(
        <h3 key={`h2-${key++}`}>
          {renderInline(trimmed.slice(3), `i${key}`)}
        </h3>,
      );
      index += 1;
      continue;
    }
    if (trimmed.startsWith("# ")) {
      blocks.push(
        <h3 key={`h1-${key++}`}>
          {renderInline(trimmed.slice(2), `i${key}`)}
        </h3>,
      );
      index += 1;
      continue;
    }
    if (/^[-*] /.test(trimmed)) {
      const items: string[] = [];
      while (
        index < lines.length &&
        /^[-*] /.test((lines[index] ?? "").trim())
      ) {
        items.push((lines[index] ?? "").trim().slice(2));
        index += 1;
      }
      blocks.push(
        <ul key={`ul-${key++}`}>
          {items.map((item) => (
            <li key={`${key}-${item}`}>
              {renderInline(item, `u${key}-${item}`)}
            </li>
          ))}
        </ul>,
      );
      continue;
    }
    if (/^\d+\. /.test(trimmed)) {
      const items: string[] = [];
      while (
        index < lines.length &&
        /^\d+\. /.test((lines[index] ?? "").trim())
      ) {
        items.push((lines[index] ?? "").trim().replace(/^\d+\. /, ""));
        index += 1;
      }
      blocks.push(
        <ol key={`ol-${key++}`}>
          {items.map((item) => (
            <li key={`${key}-${item}`}>
              {renderInline(item, `o${key}-${item}`)}
            </li>
          ))}
        </ol>,
      );
      continue;
    }
    const paragraph: string[] = [trimmed];
    index += 1;
    while (index < lines.length) {
      const next = (lines[index] ?? "").trim();
      if (
        !next ||
        next.startsWith("#") ||
        next.startsWith("```") ||
        /^[-*] /.test(next) ||
        /^\d+\. /.test(next)
      ) {
        break;
      }
      paragraph.push(next);
      index += 1;
    }
    blocks.push(
      <p key={`p-${key++}`}>{renderInline(paragraph.join(" "), `p${key}`)}</p>,
    );
  }
  if (blocks.length === 0) {
    return (
      <p className="text-sm text-ink-muted">
        No release notes were provided for this release.
      </p>
    );
  }
  return <div className="prose-doc text-sm">{blocks}</div>;
}
