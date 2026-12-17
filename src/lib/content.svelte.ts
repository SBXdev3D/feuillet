// Page content editing: the text runs and images each page draws, and the
// edits on them (change text, move, resize, delete, add images, white out,
// redact). Edits go through the editor's queue like every other change.

import { ask, open as openDialog } from "@tauri-apps/plugin-dialog";
import { SvelteMap } from "svelte/reactivity";
import { type PageContent, type Rect, contentApi, isCoreError } from "./api";
import { editor } from "./editor.svelte";

export interface ObjectRef {
  page: number;
  index: number;
}

const IMAGE_TYPES = ["png", "jpg", "jpeg", "gif", "webp"];

class Content {
  /** Each page's objects, tagged with the editor version they were read at. */
  private pages = new SvelteMap<number, { version: number; data: PageContent }>();
  private pending = new Map<string, Promise<void>>();
  selected = $state<ObjectRef | null>(null);
  /** The text run being edited in place. */
  editing = $state<ObjectRef | null>(null);

  get(page: number): PageContent | null {
    const hit = this.pages.get(page);
    return hit && hit.version === editor.version ? hit.data : null;
  }

  /** The page's geometry, also while its objects are reloading. Page
   * operations reset the cache, so it is never from another page. */
  geometry(page: number) {
    return this.pages.get(page)?.data.geometry ?? null;
  }

  /** Loads a page's objects unless the current ones are already here. */
  load(doc: number, page: number, version: number): Promise<void> {
    if (doc < 0 || this.pages.get(page)?.version === version) return Promise.resolve();
    const key = `${doc}:${page}:${version}`;
    const running = this.pending.get(key);
    if (running) return running;
    const job = contentApi
      .objects(doc, page)
      .then((data) => {
        if (editor.version === version) this.pages.set(page, { version, data });
      })
      .catch((err) => console.warn("content failed", err))
      .finally(() => this.pending.delete(key));
    this.pending.set(key, job);
    return job;
  }

  reset() {
    this.pages.clear();
    this.selected = null;
    this.editing = null;
  }

  object(ref: ObjectRef | null) {
    return ref ? (this.get(ref.page)?.objects.find((o) => o.index === ref.index) ?? null) : null;
  }

  /** Changes a text run. When its font lacks a character, offers to redraw
   * the run in a system font. */
  editText(ref: ObjectRef, text: string) {
    this.editing = null;
    return editor.run(async (doc) => {
      try {
        await editor.apply((await contentApi.editText(doc, ref.page, ref.index, text, false)).state);
      } catch (err) {
        if (!isCoreError(err) || err.kind !== "missingGlyphs") throw err;
        const missing = err.message.match(/has no (.*);/)?.[1] ?? "some of these characters";
        const replace = await ask(
          `The font of this text has no ${missing}.\n\nReplace the text in a system font instead? Its look may change.`,
          { title: "Missing characters", kind: "warning", okLabel: "Replace Font", cancelLabel: "Cancel" },
        );
        if (replace) await editor.apply((await contentApi.editText(doc, ref.page, ref.index, text, true)).state);
      }
      this.selected = null;
    });
  }

  move(ref: ObjectRef, rect: Rect) {
    return editor.run(async (doc) => {
      await editor.apply((await contentApi.move(doc, ref.page, ref.index, rect)).state);
    });
  }

  remove(ref: ObjectRef) {
    this.selected = null;
    return editor.run(async (doc) => {
      await editor.apply((await contentApi.remove(doc, ref.page, ref.index)).state);
    });
  }

  deleteSelected() {
    if (this.selected) void this.remove(this.selected);
  }

  /** Asks for an image and places it in `rect`. */
  async addImage(page: number, rect: Rect) {
    const path = await openDialog({ multiple: false, directory: false, filters: [{ name: "Images", extensions: IMAGE_TYPES }] });
    if (typeof path !== "string") return;
    return editor.run(async (doc) => {
      await editor.apply((await contentApi.addImage(doc, page, path, rect)).state);
    });
  }

  whiteout(page: number, rect: Rect) {
    return editor.run(async (doc) => {
      await editor.apply((await contentApi.whiteout(doc, page, rect)).state);
    });
  }

  redact(page: number, rect: Rect) {
    return editor.run(async (doc) => {
      const res = await contentApi.redact(doc, page, rect);
      await editor.apply(res.state);
      const r = res.value;
      const parts = [
        r.characters && `${r.characters} character${r.characters === 1 ? "" : "s"}`,
        r.objects && `${r.objects} image${r.objects === 1 ? "" : "s"} or drawing${r.objects === 1 ? "" : "s"}`,
        r.annotations && `${r.annotations} annotation${r.annotations === 1 ? "" : "s"}`,
        r.fields && `${r.fields} form field${r.fields === 1 ? "" : "s"} with ${r.fields === 1 ? "its value" : "their values"}`,
      ].filter(Boolean);
      let msg = parts.length ? `Redacted: removed ${parts.join(", ")}.` : "Redacted: nothing to remove under the box.";
      if (r.imagesCovered) msg += ` ${r.imagesCovered} image${r.imagesCovered === 1 ? " reaches" : "s reach"} outside the box and ${r.imagesCovered === 1 ? "is" : "are"} only covered.`;
      editor.notice = msg + " Save to make it permanent.";
    });
  }
}

export const content = new Content();
