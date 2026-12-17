// Page content editing: the text runs and images each page draws, and the
// edits on them (change text, move, resize, delete, add images, white out,
// redact). Edits go through the editor's queue like every other change.

import { ask, open as openDialog } from "@tauri-apps/plugin-dialog";
import { SvelteMap } from "svelte/reactivity";
import { type PageAreas, type PageContent, type Paragraph, type Rect, type RedactReport, contentApi, isCoreError } from "./api";
import { editor } from "./editor.svelte";
import { session } from "./stores.svelte";

export interface ObjectRef {
  page: number;
  index: number;
  /** Set when the run is part of a paragraph edited as one block. */
  paragraph?: Paragraph;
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

  /** Starts editing a text run, or the paragraph it belongs to. */
  async beginEdit(page: number, index: number) {
    const doc = session.doc?.id;
    this.editing = { page, index };
    if (doc === undefined) return;
    try {
      const paragraph = await contentApi.paragraphAt(doc, page, index);
      if (paragraph.lines > 1 && this.editing?.page === page && this.editing.index === index) {
        this.editing = { page, index, paragraph };
      }
    } catch {
      // Not straight text: edit the run alone.
    }
  }

  /** Changes a paragraph, wrapped to its width. Offers a system font when
   * its font lacks a character, as for single runs. */
  editParagraph(page: number, paragraph: Paragraph, text: string) {
    this.editing = null;
    return editor.run(async (doc) => {
      const go = async (replace: boolean) => {
        const res = await contentApi.editParagraph(doc, page, paragraph.indices, text, replace);
        await editor.apply(res.state);
        const { before, after } = res.value;
        if (after > before) {
          editor.notice = `The paragraph now has ${after} lines, ${after - before} more than before. Check it doesn't overlap what follows.`;
        }
      };
      try {
        await go(false);
      } catch (err) {
        if (!isCoreError(err) || err.kind !== "missingGlyphs") throw err;
        const missing = err.message.match(/has no (.*);/)?.[1] ?? "some of these characters";
        const replace = await ask(
          `The font of this paragraph has no ${missing}.\n\nRedraw the paragraph in a system font instead? Its look may change.`,
          { title: "Missing characters", kind: "warning", okLabel: "Replace Font", cancelLabel: "Cancel" },
        );
        if (replace) await go(true);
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

  /** Redacts an area. When something under it cannot be removed object by
   * object, offers to turn the page into an image instead. With
   * `editor.redactAsImage`, does that straight away. */
  redact(page: number, rect: Rect) {
    return editor.run(async (doc) => {
      if (editor.redactAsImage) return this.asImage(doc, page, [rect]);
      try {
        const res = await contentApi.redact(doc, page, rect);
        await editor.apply(res.state);
        editor.notice = describe(res.value, false);
      } catch (err) {
        if (!isCoreError(err) || err.kind !== "unremovable") throw err;
        const go = await ask(
          `${err.message}.\n\nTurn this page into an image instead? The box is applied to the image, and text elsewhere on the page will no longer be selectable or searchable.`,
          { title: "Can't remove everything", kind: "warning", okLabel: "Turn into Image", cancelLabel: "Cancel" },
        );
        if (go) await this.asImage(doc, page, [rect]);
      }
    });
  }

  private async asImage(doc: number, page: number, rects: Rect[]) {
    const res = await contentApi.redactAsImage(doc, page, rects);
    await editor.apply(res.state);
    editor.notice = describe(res.value, true);
  }

  /** Redacts many areas as one undo step (from Find and Redact). */
  redactAreas(areas: PageAreas[]) {
    return editor.run(async (doc) => {
      const res = await contentApi.redactAreas(doc, areas);
      await editor.apply(res.state);
      editor.notice = describe(res.value, false);
    });
  }
}

function describe(r: RedactReport, asImage: boolean): string {
  const n = (count: number, one: string, many = `${one}s`) => `${count} ${count === 1 ? one : many}`;
  const parts = [
    r.characters && n(r.characters, "character"),
    !asImage && r.objects && `${n(r.objects, "image")} or drawings`,
    r.annotations && n(r.annotations, "annotation"),
    r.fields && `${n(r.fields, "form field")} with ${r.fields === 1 ? "its value" : "their values"}`,
  ].filter(Boolean);
  let msg = asImage
    ? "Redacted: the page is now an image, with the box burned in. Its text is no longer selectable."
    : parts.length
      ? `Redacted: removed ${parts.join(", ")}.`
      : "Redacted: nothing to remove under the box.";
  if (asImage && parts.length) msg += ` Also removed ${parts.join(", ")}.`;
  if (r.imagesCovered)
    msg += ` ${r.imagesCovered === 1 ? "1 image reaches" : `${r.imagesCovered} images reach`} outside the box and ${r.imagesCovered === 1 ? "is" : "are"} only covered: turn on "As image" to remove ${r.imagesCovered === 1 ? "it" : "them"}.`;
  return msg + " Save to make it permanent.";
}

export const content = new Content();
