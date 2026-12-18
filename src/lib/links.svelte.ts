// Links on pages: following them, and adding or changing them with the Link
// tool.
import { SvelteMap } from "svelte/reactivity";
import { editApi, type Link, type LinkTarget, type PageLinks, type Rect } from "./api";
import { editor } from "./editor.svelte";
import { t as tr } from "./i18n.svelte";
import { viewer } from "./viewer.svelte";

export interface LinkDraft {
  page: number;
  /** null for a new link. */
  index: number | null;
  rect: Rect;
  target: LinkTarget;
}

class Links {
  private pages = new SvelteMap<number, { version: number; data: PageLinks }>();
  private pending = new Map<string, Promise<void>>();
  /** The link being added or changed with the Link tool. */
  editing = $state<LinkDraft | null>(null);

  reset() {
    this.pages.clear();
    this.pending.clear();
    this.editing = null;
  }

  load(doc: number, page: number, version: number): Promise<void> {
    if (doc < 0 || this.pages.get(page)?.version === version) return Promise.resolve();
    const key = `${doc}:${page}:${version}`;
    const running = this.pending.get(key);
    if (running) return running;
    const job = editApi
      .links(doc, page)
      .then((data) => {
        if (editor.version === version) this.pages.set(page, { version, data });
      })
      .catch((err) => console.warn("links failed", err))
      .finally(() => this.pending.delete(key));
    this.pending.set(key, job);
    return job;
  }

  get(page: number): PageLinks | null {
    return this.pages.get(page)?.data ?? null;
  }

  follow(link: Link) {
    const t = link.target;
    if (t.kind === "page") viewer.goToPage(t.page);
    else if (t.kind === "uri") void editApi.openUrl(t.uri).catch((err) => (editor.error = String(err)));
    else editor.error = tr("This link opens something Feuillet doesn't follow, such as another file.");
  }

  /** Saves the draft: adds the link, or changes the one it came from. */
  save() {
    const d = this.editing;
    if (!d) return;
    this.editing = null;
    return editor.run(async (doc) => {
      if (d.index === null) {
        const res = await editApi.addLink(doc, d.page, d.rect, d.target);
        await editor.apply(res.state);
      } else {
        await editor.apply(await editApi.updateLink(doc, d.page, d.index, null, d.target));
      }
    });
  }

  remove() {
    const d = this.editing;
    if (!d || d.index === null) return;
    const index = d.index;
    this.editing = null;
    return editor.run(async (doc) => editor.apply(await editApi.deleteLink(doc, d.page, index)));
  }
}

export const links = new Links();

export function describe(t: LinkTarget): string {
  if (t.kind === "page") return tr("Go to page {page}", { page: t.page + 1 });
  if (t.kind === "uri") return t.uri;
  return tr("Opens something else (not followed)");
}
