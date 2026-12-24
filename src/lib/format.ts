import type { PageSize } from "./api";
import { num, t } from "./i18n.svelte";

const MM_PER_PT = 25.4 / 72;

/** Named paper sizes in points, portrait. */
const PAPER: [string, number, number][] = [
  ["A3", 842, 1191],
  ["A4", 595, 842],
  ["A5", 420, 595],
  ["Letter", 612, 792],
  ["Legal", 612, 1008],
  ["Tabloid", 792, 1224],
];

/** "A4 portrait", "Letter landscape" or "210 × 99 mm". */
export function describePage({ width, height }: PageSize): string {
  const short = Math.min(width, height);
  const long = Math.max(width, height);
  const landscape = width > height;
  const named = PAPER.find(([, w, h]) => Math.abs(w - short) <= 2 && Math.abs(h - long) <= 2);
  if (named) return landscape ? t("{paper} landscape", { paper: named[0] }) : t("{paper} portrait", { paper: named[0] });
  return `${Math.round(width * MM_PER_PT)} × ${Math.round(height * MM_PER_PT)} mm`;
}

/** Groups pages by size: [["A4 portrait", 12], ["A4 landscape", 2]]. */
export function pageSizeSummary(pages: PageSize[]): [string, number][] {
  const counts = new Map<string, number>();
  for (const page of pages) {
    const label = describePage(page);
    counts.set(label, (counts.get(label) ?? 0) + 1);
  }
  return [...counts.entries()].sort((a, b) => b[1] - a[1]);
}

/** A file size: "12 KB", "2,5 MB" (French "2,5 Mo"); small files as bytes. */
export function formatSize(n: number): string {
  if (n < 1e3) return t("{size} bytes", { size: n });
  return n >= 1e6 ? t("{size} MB", { size: num(n / 1e6, 1, true) }) : t("{size} KB", { size: Math.round(n / 1e3) });
}

/** Formats an ISO date for display; returns raw PDF dates unchanged. */
export function formatDate(value: string): string {
  const date = new Date(value);
  if (!/^\d{4}-\d{2}-\d{2}T/.test(value) || Number.isNaN(date.getTime())) return value;
  return date.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

export const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
export const modKey = isMac ? "⌘" : "Ctrl+";

/** Names for annotation kinds, as the UI shows them. */
export const KIND_LABELS: Record<string, string> = {
  highlight: "Highlight",
  underline: "Underline",
  strikeOut: "Strike-out",
  squiggly: "Squiggly",
  note: "Note",
  textBox: "Text box",
  ink: "Drawing",
  square: "Rectangle",
  circle: "Ellipse",
  arrow: "Arrow",
  freeText: "Text box",
  stamp: "Stamp",
  signature: "Signature",
  measure: "Measurement",
  line: "Line",
  other: "Annotation",
};
