import type { RichText } from "../types/bifolio";

const PLACEHOLDER_SPLIT_RE =
  /(\{\s*\$?[A-Za-z0-9_.-]+\s*\}|%(?:\d+\$)?[+#0 -]?(?:\d+)?(?:\.\d+)?(?:ll|l|h)?[sdifuxXo@%]|\{\{[^}]+\}\})/g;

export function renderTextWithPlaceholders(text: string, keyPrefix = "txt") {
  const chunks = text.split(PLACEHOLDER_SPLIT_RE);
  return chunks.map((chunk, cIdx) => {
    if (!chunk) return null;
    if (PLACEHOLDER_SPLIT_RE.test(chunk)) {
      PLACEHOLDER_SPLIT_RE.lastIndex = 0;
      return (
        <span key={`${keyPrefix}-ph-${cIdx}`} className="tag-pill placeholder">
          {chunk}
        </span>
      );
    }
    PLACEHOLDER_SPLIT_RE.lastIndex = 0;
    return <span key={`${keyPrefix}-tx-${cIdx}`}>{chunk}</span>;
  });
}

export function renderSourceRichText(rt: RichText) {
  return rt.parts.map((part, pIdx) => {
    if (part.kind === "tag") {
      const label = part.value.name
        ? `⟨${part.value.id}:${part.value.name}⟩`
        : `⟨${part.value.id}:${part.value.kind}⟩`;
      return (
        <span key={`tag-${pIdx}`} className="tag-pill" title={`Inline ${part.value.kind} tag`}>
          {label}
        </span>
      );
    }
    return renderTextWithPlaceholders(part.value, `p${pIdx}`);
  });
}
