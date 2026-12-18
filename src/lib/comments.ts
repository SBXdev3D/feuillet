// Threads of annotations and replies, their filters, and their export.
import type { Annotation, PageAnnotations } from "./api";
import { KIND_LABELS } from "./format";
import { t as tr } from "./i18n.svelte";

export interface Thread {
  page: number;
  root: Annotation;
  /** Every reply below the root, oldest first, with its depth (1 = direct). */
  replies: { a: Annotation; depth: number }[];
}

export function threads(pages: PageAnnotations[]): Thread[] {
  const out: Thread[] = [];
  for (const p of pages) {
    const children = new Map<number, Annotation[]>();
    const byIndex = new Map(p.annotations.map((a) => [a.index, a]));
    for (const a of p.annotations) {
      // A reply whose parent is gone, or not listed, stands on its own.
      if (a.replyTo !== null && byIndex.has(a.replyTo) && a.replyTo !== a.index) {
        const list = children.get(a.replyTo) ?? [];
        list.push(a);
        children.set(a.replyTo, list);
      }
    }
    const isRoot = (a: Annotation) => a.replyTo === null || !byIndex.has(a.replyTo) || a.replyTo === a.index;
    for (const root of p.annotations.filter(isRoot)) {
      const replies: Thread["replies"] = [];
      const seen = new Set([root.index]);
      const walk = (index: number, depth: number) => {
        for (const r of children.get(index) ?? []) {
          if (seen.has(r.index)) continue;
          seen.add(r.index);
          replies.push({ a: r, depth });
          walk(r.index, depth + 1);
        }
      };
      walk(root.index, 1);
      out.push({ page: p.page, root, replies });
    }
  }
  return out;
}

export const kindLabel = (a: Annotation) => KIND_LABELS[a.kind] ?? a.subtype;

export interface Filter {
  /** A kind label, or "" for all. */
  kind: string;
  /** An author, "-" for none given, or "" for all. */
  author: string;
}

export function matches(t: Thread, f: Filter): boolean {
  if (f.kind && kindLabel(t.root) !== f.kind) return false;
  if (!f.author) return true;
  const want = f.author === "-" ? null : f.author;
  return [t.root, ...t.replies.map((r) => r.a)].some((a) => a.author === want);
}

const day = (iso: string | null) => (iso && /^\d{4}-\d{2}-\d{2}T/.test(iso) ? iso.slice(0, 16).replace("T", " ") : (iso ?? ""));

export function toMarkdown(title: string, list: Thread[]): string {
  const lines = [tr("# Comments: {title}", { title }), ""];
  let page = -1;
  for (const t of list) {
    if (t.page !== page) {
      page = t.page;
      if (lines[lines.length - 1] !== "") lines.push("");
      lines.push(tr("## Page {page}", { page: page + 1 }), "");
    }
    const head = [tr(kindLabel(t.root)), t.root.author, day(t.root.modified)].filter(Boolean).join(" · ");
    lines.push(`- **${head}**${t.root.contents ? `: ${oneLine(t.root.contents)}` : ""}`);
    for (const { a, depth } of t.replies) {
      const who = [a.author ?? tr("noun|Reply"), day(a.modified)].filter(Boolean).join(" · ");
      lines.push(`${"  ".repeat(depth)}- *${who}*: ${oneLine(a.contents ?? "")}`);
    }
  }
  if (!list.length) lines.push(tr("No comments."));
  return lines.join("\n") + "\n";
}

export function toCsv(list: Thread[]): string {
  const rows = [["Page", "Thread", "Type", "Author", "Date", "Text", "Reply"].map((h) => tr(h))];
  list.forEach((t, i) => {
    rows.push([String(t.page + 1), String(i + 1), tr(kindLabel(t.root)), t.root.author ?? "", day(t.root.modified), t.root.contents ?? "", tr("no")]);
    for (const { a } of t.replies) {
      rows.push([String(t.page + 1), String(i + 1), tr("noun|Reply"), a.author ?? "", day(a.modified), a.contents ?? "", tr("yes")]);
    }
  });
  return rows.map((r) => r.map(csvCell).join(",")).join("\r\n") + "\r\n";
}

function csvCell(v: string): string {
  // A leading = + - @ would run as a formula in a spreadsheet.
  const safe = /^[=+\-@\t\r]/.test(v) ? `'${v}` : v;
  return /[",\r\n]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe;
}

const oneLine = (s: string) => s.replace(/\s*\n\s*/g, " / ").trim();
