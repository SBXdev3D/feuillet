// Page ranges as people type them: "1-3, 5, 8-" (one-based, "8-" runs to
// the last page). Parsed to zero-based page indices.

/** The pages in `text`, zero-based and in order, or an error message. */
export function parsePageRanges(text: string, pageCount: number): number[] | string {
  const out: number[] = [];
  const seen = new Set<number>();
  for (const part of text.split(/[,;]/).map((p) => p.trim()).filter(Boolean)) {
    const m = part.match(/^(\d+)?\s*(?:(-|–)\s*(\d+)?)?$/);
    if (!m || (!m[1] && !m[3])) return `"${part}" is not a page or a range`;
    const from = m[1] ? Number(m[1]) : 1;
    const to = m[2] ? (m[3] ? Number(m[3]) : pageCount) : from;
    if (from < 1 || to > pageCount || from > to) return `"${part}" is outside pages 1–${pageCount}`;
    for (let p = from; p <= to; p++) {
      if (!seen.has(p)) {
        seen.add(p);
        out.push(p - 1);
      }
    }
  }
  return out.length ? out : "no pages given";
}

/** Splits `text` into separate ranges, each parsed: for splitting a file. */
export function parseRangeGroups(text: string, pageCount: number): number[][] | string {
  const groups: number[][] = [];
  for (const part of text.split(/[,;]/).map((p) => p.trim()).filter(Boolean)) {
    const pages = parsePageRanges(part, pageCount);
    if (typeof pages === "string") return pages;
    groups.push(pages);
  }
  return groups.length ? groups : "no pages given";
}
