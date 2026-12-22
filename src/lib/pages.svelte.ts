// Form filling and page operations (rotate, delete, insert, reorder, merge,
// extract). Both edit through the editor's queue, so they undo, redo and mark
// the document unsaved like annotation edits.

import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { SvelteSet } from "svelte/reactivity";
import {
  type DocState,
  type FieldValue,
  type FormField,
  type PageGeometry,
  type Widget,
  errorMessage,
  formApi,
  pageApi,
} from "./api";
import { content } from "./content.svelte";
import { links } from "./links.svelte";
import { editor } from "./editor.svelte";
import { t } from "./i18n.svelte";
import { viewer } from "./viewer.svelte";

export interface PlacedWidget {
  field: FormField;
  widget: Widget;
}

class Forms {
  fields = $state<FormField[]>([]);
  geometry = $state<Record<string, PageGeometry>>({});
  private loaded = "";

  /** Widgets by page. */
  byPage = $derived.by(() => {
    const map = new Map<number, PlacedWidget[]>();
    for (const field of this.fields) {
      for (const widget of field.widgets) {
        const list = map.get(widget.page) ?? [];
        list.push({ field, widget });
        map.set(widget.page, list);
      }
    }
    return map;
  });

  /** Fetches the fields, once per document version. */
  async load(doc: number, version: number) {
    const key = `${doc}:${version}`;
    if (doc < 0 || key === this.loaded) return;
    this.loaded = key;
    try {
      const res = await formApi.fields(doc);
      if (this.loaded !== key) return;
      this.fields = res.fields;
      this.geometry = res.pages;
    } catch (err) {
      console.warn("form fields failed", err);
    }
  }

  reset() {
    this.fields = [];
    this.geometry = {};
    this.loaded = "";
  }

  set(name: string, value: FieldValue) {
    return editor.run(async (doc) => {
      const res = await formApi.setField(doc, name, value);
      await editor.apply(res.state);
    });
  }
}

export const forms = new Forms();

class Pages {
  /** Pages picked in the thumbnails. */
  selected = new SvelteSet<number>();
  /** Where shift-click ranges start. */
  anchor = 0;

  reset() {
    this.selected.clear();
    this.anchor = 0;
  }

  /** The selected pages in order, or the current page when none is selected. */
  targets(): number[] {
    const picked = [...this.selected].sort((a, b) => a - b);
    return picked.length ? picked : [viewer.currentPage];
  }

  click(page: number, event: MouseEvent) {
    const toggle = event.metaKey || event.ctrlKey;
    if (event.shiftKey) {
      const [a, b] = [Math.min(this.anchor, page), Math.max(this.anchor, page)];
      if (!toggle) this.selected.clear();
      for (let p = a; p <= b; p++) this.selected.add(p);
    } else if (toggle) {
      if (this.selected.has(page)) this.selected.delete(page);
      else this.selected.add(page);
      this.anchor = page;
    } else {
      this.selected.clear();
      this.selected.add(page);
      this.anchor = page;
    }
    viewer.goToPage(page);
  }

  selectAll() {
    const count = viewer.doc?.pageCount ?? 0;
    for (let p = 0; p < count; p++) this.selected.add(p);
  }

  private edit(f: (doc: number) => Promise<DocState>, then?: () => void) {
    return editor.run(async (doc) => {
      editor.selected = null;
      editor.prompt = null;
      const state = await f(doc);
      content.reset(); // page sizes and order changed
      links.reset();
      await editor.apply(state);
      then?.();
    });
  }

  rotate(degrees: number) {
    const pages = this.targets();
    return this.edit((doc) => pageApi.rotate(doc, pages, degrees));
  }

  remove() {
    const pages = this.targets();
    const count = viewer.doc?.pageCount ?? 0;
    if (pages.length >= count) {
      editor.error = t("A document needs at least one page.");
      return;
    }
    return this.edit(
      (doc) => pageApi.remove(doc, pages),
      () => {
        this.selected.clear();
        const first = Math.min(pages[0]!, (viewer.doc?.pageCount ?? 1) - 1);
        viewer.goToPage(first);
      },
    );
  }

  /** Adds a blank page after the selection (or the current page). */
  insertBlank() {
    const at = Math.max(...this.targets()) + 1;
    return this.edit(
      (doc) => pageApi.insertBlank(doc, at),
      () => {
        this.selected.clear();
        this.selected.add(at);
        this.anchor = at;
        viewer.goToPage(at);
      },
    );
  }

  /** Moves the selected pages (or `dragged`) so they start before `target`
   * (a position in the current order; the page count means the end). */
  move(target: number, dragged: number[]) {
    const count = viewer.doc?.pageCount ?? 0;
    const moving = [...dragged].sort((a, b) => a - b);
    const rest = [...Array(count).keys()].filter((p) => !moving.includes(p));
    const at = rest.filter((p) => p < target).length;
    const order = [...rest.slice(0, at), ...moving, ...rest.slice(at)];
    if (order.every((p, i) => p === i)) return;
    return this.edit(
      (doc) => pageApi.reorder(doc, order),
      () => {
        this.selected.clear();
        moving.forEach((_, i) => this.selected.add(at + i));
        this.anchor = at;
        viewer.goToPage(at);
      },
    );
  }

  /** Asks for a PDF and inserts its pages after the selection. */
  async merge() {
    const picked = await openDialog({ multiple: false, directory: false, filters: [{ name: "PDF", extensions: ["pdf"] }] });
    if (typeof picked !== "string") return;
    const at = this.selected.size ? Math.max(...this.selected) + 1 : (viewer.doc?.pageCount ?? 0);
    return this.edit(
      (doc) => pageApi.merge(doc, picked, at),
      () => viewer.goToPage(at),
    );
  }

  /** Saves the selected pages (or the current page) as a new PDF. */
  async extract() {
    const pages = this.targets();
    const doc = viewer.doc;
    if (!doc) return;
    const stem = (doc.fileName ?? t("Untitled")).replace(/\.pdf$/i, "");
    // A file name: page numbers without digit grouping.
    const label =
      pages.length === 1
        ? t("page {n}", { n: String(pages[0]! + 1) })
        : t("pages {from}-{to}", { from: String(pages[0]! + 1), to: String(pages.at(-1)! + 1) });
    let path = await saveDialog({ defaultPath: `${stem} (${label}).pdf`, filters: [{ name: "PDF", extensions: ["pdf"] }] });
    if (!path) return;
    if (!/\.pdf$/i.test(path)) path += ".pdf";
    const target = path;
    await editor.run(async (id) => {
      try {
        await pageApi.extract(id, pages, target);
      } catch (err) {
        throw new Error(t("Couldn't extract the pages: {reason}", { reason: errorMessage(err) }));
      }
    });
  }
}

export const pages = new Pages();
