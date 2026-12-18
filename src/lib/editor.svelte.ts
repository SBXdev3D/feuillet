// Editing state: the active tool and its style, each page's annotations, the
// selection, and the undo/redo/dirty state. Edits run one at a time.

import { SvelteMap } from "svelte/reactivity";
import { t } from "./i18n.svelte";
import {
  contentApi,
  editApi,
  errorMessage,
  type AnnotEdit,
  type AnnotSpec,
  type Annotation,
  type Color,
  type DocState,
  type MarkupStyle,
  type PageAnnotations,
  type Rect,
} from "./api";
import { fromView, toView, viewRectToPdf, type ViewRect } from "./geometry";
import { session } from "./stores.svelte";
import { viewer } from "./viewer.svelte";

export type MarkupTool = MarkupStyle;
export type DrawTool = "ink" | "square" | "circle" | "arrow";
export type RedactTool = "redact" | "whiteout";
/** Content tools change what the page draws, not annotations on top of it. */
export type ContentTool = "edit" | "image" | RedactTool;
export type SignTool = "sign" | "stamp";
export type Tool = "select" | MarkupTool | DrawTool | "text" | "note" | ContentTool | SignTool | "link" | "fields";

export const MARKUP_TOOLS: MarkupTool[] = ["highlight", "underline", "strikeOut", "squiggly"];
export const DRAW_TOOLS: DrawTool[] = ["ink", "square", "circle", "arrow"];
export const REDACT_TOOLS: RedactTool[] = ["redact", "whiteout"];
export const CONTENT_TOOLS: ContentTool[] = ["edit", "image", "redact", "whiteout"];
export const SIGN_TOOLS: SignTool[] = ["sign", "stamp"];

/** Stamps offered, with their colours; any other text can be typed. */
export const STAMPS: { label: string; color: Color }[] = [
  { label: "Approved", color: "#30a46c" },
  { label: "Draft", color: "#3e63dd" },
  { label: "Confidential", color: "#e5484d" },
  { label: "Rejected", color: "#e5484d" },
  { label: "Final", color: "#1c1c1c" },
];

export const TOOL_LABELS: Record<Tool, string> = {
  select: "Select",
  highlight: "Highlight",
  underline: "Underline",
  strikeOut: "Strike out",
  squiggly: "Squiggly",
  ink: "Freehand",
  square: "Rectangle",
  circle: "Ellipse",
  arrow: "Arrow",
  text: "Text box",
  note: "Note",
  edit: "Edit content",
  image: "Image",
  redact: "Redact",
  whiteout: "White out",
  fields: "Form fields",
  sign: "Signature",
  stamp: "Stamp",
  link: "Link",
};

export const PALETTE: Color[] = ["#ffd400", "#ff8a3d", "#e5484d", "#30a46c", "#3e63dd", "#8e4ec6", "#1c1c1c"];
export const WIDTHS = [1, 2, 3, 5, 8];
export const FONT_SIZES = [9, 10, 12, 14, 18, 24, 32, 48];

export const isMarkupTool = (t: Tool): t is MarkupTool => (MARKUP_TOOLS as Tool[]).includes(t);
export const isDrawTool = (t: Tool): t is DrawTool => (DRAW_TOOLS as Tool[]).includes(t);
export const isRedactTool = (t: Tool): t is RedactTool => (REDACT_TOOLS as Tool[]).includes(t);
export const isContentTool = (t: Tool): t is ContentTool => (CONTENT_TOOLS as Tool[]).includes(t);
export const isSignTool = (t: Tool): t is SignTool => (SIGN_TOOLS as Tool[]).includes(t);

/** A text field open on a page, in view-space points. */
export interface TextPrompt {
  page: number;
  x: number;
  y: number;
  /** note and text: new annotations; pageText: new text in the page
   * content; edit: an annotation's text. */
  mode: "note" | "text" | "pageText" | "edit";
  /** For "edit": the annotation whose text changes. */
  index?: number;
  initial: string;
}

export interface Selected {
  page: number;
  index: number;
}

class Editor {
  tool = $state<Tool>("select");
  lastMarkup = $state<MarkupTool>("highlight");
  lastDraw = $state<DrawTool>("ink");
  lastRedact = $state<RedactTool>("redact");
  lastSign = $state<SignTool>("sign");
  stampLabel = $state("Approved");

  /** The stamp's text as placed: a preset in the interface's language, or
   * what was typed. */
  stampText(): string {
    const label = this.stampLabel.trim();
    return STAMPS.some((s) => s.label === label) ? t(label) : label;
  }
  stampColor = $state<Color>("#30a46c");
  /** The saved signature image, loaded on first use; empty if there is none. */
  signature = $state<number[] | null>(null);
  signatureUrl = $state<string | null>(null);
  signatureDialog = $state(false);
  /** Written as the author of new annotations and replies. */
  author = $state("");
  /** Redact by turning the page into an image with the box burned in. */
  redactAsImage = $state(false);

  markupColor = $state<Color>("#ffd400");
  drawColor = $state<Color>("#e5484d");
  textColor = $state<Color>("#1c1c1c");
  noteColor = $state<Color>("#ffd400");
  width = $state(2);
  fontSize = $state(14);

  annots = new SvelteMap<number, PageAnnotations>();
  selected = $state<Selected | null>(null);
  prompt = $state<TextPrompt | null>(null);
  docState = $state<DocState | null>(null);
  /** Bumped after every change, so lists of all annotations refetch. */
  version = $state(0);
  busy = $state(false);
  error = $state<string | null>(null);
  /** Information after an edit, such as what a redaction removed. */
  notice = $state<string | null>(null);

  private pending = new Map<number, Promise<void>>();
  private queue: Promise<unknown> = Promise.resolve();
  private docId = -1;

  /** Called when a document opens or closes. */
  reset(state: DocState | null, docId: number) {
    this.docId = docId;
    this.docState = state;
    this.annots.clear();
    this.pending.clear();
    this.selected = null;
    this.prompt = null;
    this.error = null;
    this.notice = null;
    this.tool = "select";
    this.version++;
  }

  setTool(tool: Tool) {
    this.tool = tool;
    this.prompt = null;
    if (tool !== "select") this.selected = null;
    if (isMarkupTool(tool)) this.lastMarkup = tool;
    if (isDrawTool(tool)) this.lastDraw = tool;
    if (isRedactTool(tool)) this.lastRedact = tool;
    if (isSignTool(tool)) {
      this.lastSign = tool;
      if (tool === "sign") void this.loadSignature();
    }
  }

  colorFor(tool: Tool): Color {
    if (isMarkupTool(tool)) return this.markupColor;
    if (isDrawTool(tool)) return this.drawColor;
    if (tool === "text" || tool === "edit") return this.textColor;
    if (tool === "stamp") return this.stampColor;
    return this.noteColor;
  }

  setColorFor(tool: Tool, color: Color) {
    if (isMarkupTool(tool)) this.markupColor = color;
    else if (isDrawTool(tool)) this.drawColor = color;
    else if (tool === "text" || tool === "edit") this.textColor = color;
    else if (tool === "stamp") this.stampColor = color;
    else this.noteColor = color;
  }

  // ---- Reading ----------------------------------------------------------------

  /** Loads a page's annotations; resolves when they are in `annots`, also
   * when a load for that page was already running. */
  load(page: number): Promise<void> {
    const doc = this.docId;
    if (doc < 0 || this.annots.has(page)) return Promise.resolve();
    const running = this.pending.get(page);
    if (running) return running;
    const job = editApi
      .listAnnots(doc, page)
      .then((listed) => {
        if (this.docId === doc) this.annots.set(page, listed);
      })
      .catch((err) => console.warn(`list_annots ${page} failed`, err))
      .finally(() => this.pending.delete(page));
    this.pending.set(page, job);
    return job;
  }

  get selectedAnnotation(): Annotation | null {
    const s = this.selected;
    if (!s) return null;
    return this.annots.get(s.page)?.annotations.find((a) => a.index === s.index) ?? null;
  }

  // ---- Editing ----------------------------------------------------------------

  /** Runs edits one after another; errors show in the banner. */
  run<T>(f: (doc: number) => Promise<T>): Promise<T | undefined> {
    const doc = this.docId;
    const next = this.queue.then(async () => {
      if (doc < 0 || doc !== this.docId) return undefined;
      this.busy = true;
      try {
        return await f(doc);
      } catch (err) {
        this.error = errorMessage(err);
        return undefined;
      } finally {
        this.busy = false;
      }
    });
    this.queue = next;
    return next;
  }

  /** Applies the state an edit, undo or redo returned. */
  async apply(state: DocState) {
    this.docState = state;
    viewer.applyChange(state.rev, state.changed);
    if (state.changed === null) {
      this.annots.clear();
      await session.refreshInfo();
    } else {
      for (const p of state.changed) this.annots.delete(p);
    }
    this.version++;
  }

  /** The name kept from last time, or the account's name. */
  async initAuthor() {
    let name = localStorage.getItem("feuillet.author");
    if (name === null) name = (await editApi.userName().catch(() => null)) ?? "";
    await this.setAuthor(name);
  }

  async setAuthor(name: string) {
    this.author = name.trim();
    localStorage.setItem("feuillet.author", this.author);
    await editApi.setAuthor(this.author || null).catch(() => {});
  }

  reply(page: number, parent: number, text: string) {
    return this.run(async (doc) => {
      const res = await editApi.addReply(doc, page, parent, text);
      await this.apply(res.state);
      return res.value;
    });
  }

  /** Loads the saved signature, once; asks for one if there is none. */
  async loadSignature() {
    if (this.signature === null) {
      const saved = await editApi.savedSignature().catch(() => null);
      this.setSignature(saved ?? []);
    }
    if (!this.signature?.length) this.signatureDialog = true;
  }

  setSignature(bytes: number[]) {
    if (this.signatureUrl) URL.revokeObjectURL(this.signatureUrl);
    this.signature = bytes;
    this.signatureUrl = bytes.length ? URL.createObjectURL(new Blob([new Uint8Array(bytes)])) : null;
  }

  /** Places the saved signature in `rect` (PDF space). */
  sign(page: number, rect: Rect) {
    const image = this.signature;
    if (!image?.length) {
      this.signatureDialog = true;
      return;
    }
    return this.run(async (doc) => {
      const res = await editApi.addSignature(doc, page, rect, image);
      await this.apply(res.state);
      return res.value;
    });
  }

  add(page: number, spec: AnnotSpec, select = true) {
    return this.run(async (doc) => {
      const res = await editApi.addAnnot(doc, page, spec);
      await this.apply(res.state);
      if (select && this.tool === "select") this.selected = { page, index: res.value };
      return res.value;
    });
  }

  update(page: number, index: number, edit: AnnotEdit) {
    return this.run(async (doc) => {
      const res = await editApi.updateAnnot(doc, page, index, edit);
      await this.apply(res.state);
      this.selected = { page, index: res.value };
      return res.value;
    });
  }

  remove(page: number, index: number) {
    return this.run(async (doc) => {
      const res = await editApi.deleteAnnot(doc, page, index);
      this.selected = null;
      await this.apply(res.state);
    });
  }

  /** Opens a text field, just under the annotation, for its text or comment. */
  editText(page: number, index: number) {
    const listed = this.annots.get(page);
    const a = listed?.annotations.find((x) => x.index === index);
    if (!listed || !a) return;
    const r = toView(listed.geometry, a.rect);
    this.selected = { page, index };
    this.prompt = { page, x: r.x, y: r.y + r.height, mode: "edit", index, initial: a.contents ?? "" };
  }

  deleteSelected() {
    const s = this.selected;
    if (s) void this.remove(s.page, s.index);
  }

  /** Restyles the selected annotation, if Feuillet made it. */
  async restyle(patch: { color?: Color; width?: number; size?: number }) {
    const s = this.selected;
    if (!s) return;
    // The page's list may be reloading after the previous edit.
    if (!this.annots.has(s.page)) await this.load(s.page);
    const spec = this.selectedAnnotation?.spec;
    if (!spec || this.selected !== s || spec.kind === "signature") return;
    const next = { ...spec };
    if (patch.color) next.color = patch.color;
    if (patch.width !== undefined && "width" in next) next.width = patch.width;
    if (patch.size !== undefined && next.kind === "textBox") next.size = patch.size;
    void this.update(s.page, s.index, { op: "replace", spec: next });
  }

  undo() {
    if (!this.docState?.canUndo) return;
    void this.run(async (doc) => {
      this.selected = null;
      this.prompt = null;
      await this.apply(await editApi.undo(doc));
    });
  }

  redo() {
    if (!this.docState?.canRedo) return;
    void this.run(async (doc) => {
      this.selected = null;
      this.prompt = null;
      await this.apply(await editApi.redo(doc));
    });
  }

  /** Waits for queued edits, so saving captures all of them. */
  settle(): Promise<unknown> {
    return this.queue;
  }

  // ---- Creating from gestures ---------------------------------------------------

  /** Markup over the current text selection, one annotation per page. */
  markupSelection(style: MarkupStyle) {
    const byPage = selectionRectsByPage();
    window.getSelection()?.removeAllRanges();
    for (const [page, quads] of byPage) {
      if (quads.length) void this.add(page, { kind: "markup", style, quads, color: this.markupColor }, false);
    }
  }

  commitPrompt(text: string) {
    const p = this.prompt;
    this.prompt = null;
    if (!p) return;
    const geometry = this.annots.get(p.page)?.geometry ?? viewer.texts.get(p.page)?.geometry;
    if (p.mode === "edit") {
      if (p.index !== undefined && text !== p.initial) {
        void this.update(p.page, p.index, { op: "setText", text });
      }
      return;
    }
    if (!geometry || !text.trim()) return;
    const at = fromView(geometry, p.x, p.y);
    if (p.mode === "pageText") {
      const [size, color] = [this.fontSize, this.textColor];
      void this.run(async (doc) => {
        await this.apply((await contentApi.addText(doc, p.page, at, text, size, color)).state);
      });
    } else if (p.mode === "note") {
      void this.add(p.page, { kind: "note", at, text, color: this.noteColor });
    } else {
      void this.add(p.page, { kind: "textBox", at, text, size: this.fontSize, color: this.textColor });
    }
  }
}

// ---- Selection → rectangles -----------------------------------------------------

/**
 * The selected text as PDF rectangles, grouped by page and merged per line.
 * Works from the text layer's spans, never the separator spans, whose boxes
 * sit at the page's top-left corner.
 */
function selectionRectsByPage(): Map<number, Rect[]> {
  const out = new Map<number, Rect[]>();
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed) return out;
  const scale = viewer.layout.scale;

  for (let i = 0; i < sel.rangeCount; i++) {
    const range = sel.getRangeAt(i);
    const spans = document.querySelectorAll<HTMLElement>(".text-layer > span:not(.sep)");
    const perPage = new Map<number, ViewRect[]>();
    for (const span of spans) {
      const textNode = span.firstChild;
      if (!textNode || !range.intersectsNode(span)) continue;
      const pageEl = span.closest<HTMLElement>(".page");
      const page = Number(pageEl?.dataset.page) - 1;
      if (!pageEl || !(page >= 0)) continue;

      const part = document.createRange();
      part.selectNodeContents(textNode);
      if (span.contains(range.startContainer)) part.setStart(range.startContainer, range.startOffset);
      if (span.contains(range.endContainer)) part.setEnd(range.endContainer, range.endOffset);
      if (part.collapsed) continue;

      const origin = pageEl.getBoundingClientRect();
      const list = perPage.get(page) ?? [];
      for (const r of part.getClientRects()) {
        if (r.width < 0.5 || r.height < 0.5) continue;
        list.push({
          x: (r.left - origin.left) / scale,
          y: (r.top - origin.top) / scale,
          width: r.width / scale,
          height: r.height / scale,
        });
      }
      perPage.set(page, list);
    }

    for (const [page, rects] of perPage) {
      const geometry = viewer.texts.get(page)?.geometry ?? editor.annots.get(page)?.geometry;
      if (!geometry) continue;
      const merged = mergeLines(rects).map((r) => viewRectToPdf(geometry, r));
      out.set(page, [...(out.get(page) ?? []), ...merged]);
    }
  }
  return out;
}

/** Joins rectangles that sit on the same line and touch or nearly touch. */
function mergeLines(rects: ViewRect[]): ViewRect[] {
  const sorted = [...rects].sort((a, b) => a.y - b.y || a.x - b.x);
  const out: ViewRect[] = [];
  for (const r of sorted) {
    const last = out[out.length - 1];
    if (last) {
      const overlap = Math.min(last.y + last.height, r.y + r.height) - Math.max(last.y, r.y);
      const sameLine = overlap > 0.5 * Math.min(last.height, r.height);
      const gap = r.x - (last.x + last.width);
      if (sameLine && gap < 0.6 * Math.max(last.height, r.height) && gap > -last.width) {
        const x = Math.min(last.x, r.x);
        const y = Math.min(last.y, r.y);
        last.width = Math.max(last.x + last.width, r.x + r.width) - x;
        last.height = Math.max(last.y + last.height, r.y + r.height) - y;
        last.x = x;
        last.y = y;
        continue;
      }
    }
    out.push({ ...r });
  }
  return out;
}

export const editor = new Editor();
