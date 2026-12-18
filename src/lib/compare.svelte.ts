// Comparing the active document (old, on the left) with the one beside it
// (new, on the right): the changes, which one is selected, and whether the
// result still matches the documents.
import { listen } from "@tauri-apps/api/event";
import { editApi, errorMessage, type Change, type ChangeKind, type CompareProgress, type Comparison } from "./api";
import { editor } from "./editor.svelte";
import { t, tn } from "./i18n.svelte";
import { session } from "./stores.svelte";
import { viewer } from "./viewer.svelte";

class CompareStore {
  result = $state<Comparison | null>(null);
  /** The documents compared, and their revisions then. */
  old = $state<number | null>(null);
  new = $state<number | null>(null);
  private revs = $state<[number, number]>([0, 0]);
  index = $state(-1);
  running = $state(false);
  progress = $state<CompareProgress | null>(null);
  error = $state<string | null>(null);
  /** Where the pane beside should scroll to: a page and points from its top. */
  besideFocus = $state<{ page: number; y: number; seq: number } | null>(null);

  get active(): boolean {
    return this.result !== null || this.running || this.error !== null;
  }

  /** Shown on the documents compared, as they are arranged now. */
  get shown(): boolean {
    return this.result !== null && session.doc?.id === this.old && session.beside === this.new;
  }

  /** Either document changed since the comparison. */
  get stale(): boolean {
    if (this.old === null || this.new === null) return false;
    return revOf(this.old) !== this.revs[0] || revOf(this.new) !== this.revs[1];
  }

  get current(): Change | null {
    return this.result?.changes[this.index] ?? null;
  }

  /** Compares the active document with the one beside it, choosing another
   * open document, or a file, when nothing is beside it. */
  async start() {
    const left = session.doc?.id;
    if (left === undefined) return;
    if (session.beside === null) {
      const other = session.tabs.find((t) => t.doc.id !== left);
      if (other) session.showBeside(other.doc.id);
      else {
        await session.chooseFile();
        const added = session.doc?.id;
        if (added === undefined || added === left) return;
        await session.activate(left);
        session.showBeside(added);
      }
    }
    if (session.beside === null) return;
    await this.run(left, session.beside);
  }

  private async run(old: number, newDoc: number) {
    session.inStep = false;
    this.running = true;
    this.error = null;
    this.progress = null;
    this.result = null;
    this.index = -1;
    this.old = old;
    this.new = newDoc;
    await editor.settle();
    this.revs = [revOf(old), revOf(newDoc)];
    const stop = await listen<CompareProgress>("feuillet://compare-progress", (e) => (this.progress = e.payload)).catch(() => null);
    try {
      this.result = await editApi.compare(old, newDoc);
      if (this.result.changes.length) this.select(0);
    } catch (err) {
      const msg = errorMessage(err);
      if (msg === "cancelled") this.clear();
      else this.error = msg;
    } finally {
      this.running = false;
      stop?.();
    }
  }

  async again() {
    if (this.old !== null && this.new !== null) await this.run(this.old, this.new);
  }

  cancel() {
    void editApi.compareCancel();
  }

  clear() {
    this.result = null;
    this.error = null;
    this.old = this.new = null;
    this.index = -1;
    this.besideFocus = null;
  }

  /** Selects change `i` and shows it on both sides. */
  select(i: number) {
    const changes = this.result?.changes ?? [];
    if (!changes.length) return;
    this.index = ((i % changes.length) + changes.length) % changes.length;
    const c = changes[this.index]!;
    const pair = (side: "old" | "new", page: number) => {
      const p = this.result!.pairs.find((x) => (side === "old" ? x[0] : x[1]) === page);
      return p ? (side === "old" ? p[1] : p[0]) : null;
    };
    // A whole page is shown from its top.
    const whole = c.kind === "pageAdded" || c.kind === "pageRemoved";
    const oldArea = whole ? undefined : c.old?.areas[0];
    const newArea = whole ? undefined : c.new?.areas[0];
    const oldPage = c.old?.page ?? (c.new ? pair("new", c.new.page) : null);
    const newPage = c.new?.page ?? (c.old ? pair("old", c.old.page) : null);
    if (this.shown && oldPage !== null) viewer.goToPage(oldPage, oldArea ? oldArea.rect.y : undefined, oldArea?.rect.x);
    if (newPage !== null) this.besideFocus = { page: newPage, y: newArea ? newArea.rect.y : 0, seq: (this.besideFocus?.seq ?? 0) + 1 };
  }

  step(direction: 1 | -1) {
    this.select(this.index + direction);
  }
}

function revOf(id: number): number {
  if (session.doc?.id === id) return editor.docState?.rev ?? session.doc.rev;
  const tab = session.tabs.find((t) => t.doc.id === id);
  return tab?.state?.rev ?? tab?.doc.rev ?? -1;
}

/** A short description of a change. */
export function describe(c: Change): string {
  switch (c.kind) {
    case "replaced":
      return t("“{old}” became “{new}”", { old: c.old!.text, new: c.new!.text });
    case "deleted":
      return t("Removed “{text}” on page {page}", { text: c.old!.text, page: c.old!.page + 1 });
    case "inserted":
      return t("Added “{text}” on page {page}", { text: c.new!.text, page: c.new!.page + 1 });
    case "visual":
      return tn(c.old!.areas.length, "page {page} looks different in one place", "page {page} looks different in {n} places", { page: c.old!.page + 1 });
    case "pageAdded":
      return t("Page {page} was added", { page: c.new!.page + 1 });
    case "pageRemoved":
      return t("Page {page} was removed", { page: c.old!.page + 1 });
  }
}

/** The colour class for one side of a change: what was removed (old side),
 * added (new side), or only looks different. */
export function tone(kind: ChangeKind, side: "old" | "new"): "removed" | "added" | "looks" {
  if (kind === "visual") return "looks";
  return side === "old" ? "removed" : "added";
}

export const compare = new CompareStore();
