// Viewer state: zoom, layout, scrolling, wanted pages, page text and search.
//
// Layout is computed, not measured: every page's box comes from its size in
// points, so the scrollbar is right from the first frame and only the pages
// near the viewport are put in the DOM.

import { tick } from "svelte";
import { SvelteMap } from "svelte/reactivity";
import {
  viewerApi,
  type DocInfo,
  type PageGeometry,
  type PageText,
  type Rect,
  type SearchOptions,
  type SearchResults,
  errorMessage,
} from "./api";
import { toView as viewRectOf } from "./geometry";

/** CSS pixels per PDF point at 100 % (actual size). */
export const PX_PER_PT = 96 / 72;
/** Space between pages and around the column, in CSS px. */
export const GAP = 16;
export const PAD = 24;
export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 16;
/** Above this zoom, pages are drawn as tiles. */
export const TILE_ZOOM = 4;
/** Whole-page images above this many device pixels switch to tiles too. */
export const TILE_PIXELS = 16_000_000;
export const ZOOM_STEPS = [0.1, 0.25, 0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 5, 6, 8, 12, 16];

export type ZoomMode = "auto" | "fit-width" | "fit-page" | "custom";

/** One page per row, two facing pages, or two with the first page (the
 * cover) alone on the right, as in a printed book. */
export type Spreads = "single" | "two" | "two-cover";

const SPREADS_KEY = "feuillet.spreads";

/** The rows of pages: each row lists its pages (one or two), and whether a
 * lone page sits on the right of the spine. */
export function spreadRows(count: number, spreads: Spreads): { pages: number[]; right: boolean }[] {
  const rows: { pages: number[]; right: boolean }[] = [];
  if (spreads === "single") {
    for (let i = 0; i < count; i++) rows.push({ pages: [i], right: false });
    return rows;
  }
  let i = 0;
  if (spreads === "two-cover" && count > 0) {
    rows.push({ pages: [0], right: true });
    i = 1;
  }
  for (; i < count; i += 2) rows.push({ pages: i + 1 < count ? [i, i + 1] : [i], right: false });
  return rows;
}

export interface RedactMarks {
  items: { page: number; rects: Rect[]; on: boolean }[];
  pages: Record<string, PageGeometry>;
  /** The item last picked in the list. */
  current: number;
}

/** Where a document was left: its page and zoom. */
export interface SavedView {
  page: number;
  zoomMode: ZoomMode;
  zoom: number;
}

export interface Layout {
  /** CSS px per point. */
  scale: number;
  tops: number[];
  lefts: number[];
  widths: number[];
  heights: number[];
  contentWidth: number;
  contentHeight: number;
}

export interface Viewport {
  top: number;
  left: number;
  width: number;
  height: number;
}

interface SearchState {
  open: boolean;
  query: string;
  options: SearchOptions;
  results: SearchResults | null;
  /** Index of the current hit, -1 for none. */
  index: number;
  busy: boolean;
  error: string | null;
}

function computeLayout(doc: DocInfo | null, scale: number, viewportWidth: number, spreads: Spreads = "single"): Layout {
  const pages = doc?.pages ?? [];
  const n = pages.length;
  const tops = new Array<number>(n);
  const lefts = new Array<number>(n);
  const widths = new Array<number>(n);
  const heights = new Array<number>(n);
  for (let i = 0; i < n; i++) {
    widths[i] = Math.round(pages[i]!.width * scale);
    heights[i] = Math.round(pages[i]!.height * scale);
  }
  const rows = spreadRows(n, spreads);
  if (spreads === "single") {
    const maxWidth = n ? Math.max(...widths) : 0;
    const contentWidth = Math.max(viewportWidth, maxWidth + 2 * PAD);
    let y = PAD;
    for (let i = 0; i < n; i++) {
      tops[i] = y;
      lefts[i] = Math.round((contentWidth - widths[i]!) / 2);
      y += heights[i]! + GAP;
    }
    return { scale, tops, lefts, widths, heights, contentWidth, contentHeight: n ? y - GAP + PAD : 0 };
  }

  // Facing pages meet at a spine in the middle; each side is as wide as the
  // widest page on that side, so the spine stays straight.
  let leftSide = 0;
  let rightSide = 0;
  for (const row of rows) {
    const [a, b] = row.pages;
    if (b !== undefined) {
      leftSide = Math.max(leftSide, widths[a!]!);
      rightSide = Math.max(rightSide, widths[b]!);
    } else if (row.right) rightSide = Math.max(rightSide, widths[a!]!);
    else leftSide = Math.max(leftSide, widths[a!]!);
  }
  const half = Math.max(leftSide, rightSide) + GAP / 2;
  const contentWidth = Math.max(viewportWidth, 2 * half + 2 * PAD);
  const spine = contentWidth / 2;
  let y = PAD;
  for (const row of rows) {
    const [a, b] = row.pages;
    // Rows are top-aligned, so pages in a row share a top (see pageAt).
    if (b !== undefined) {
      lefts[a!] = Math.round(spine - GAP / 2 - widths[a!]!);
      lefts[b] = Math.round(spine + GAP / 2);
      tops[a!] = tops[b] = y;
      y += Math.max(heights[a!]!, heights[b]!) + GAP;
    } else {
      lefts[a!] = Math.round(row.right ? spine + GAP / 2 : spine - GAP / 2 - widths[a!]!);
      tops[a!] = y;
      y += heights[a!]! + GAP;
    }
  }
  return { scale, tops, lefts, widths, heights, contentWidth, contentHeight: n ? y - GAP + PAD : 0 };
}

/** Index of the last row whose top is at or above `y`: its first page. */
export function pageAt(layout: Layout, y: number): number {
  let lo = 0;
  let hi = layout.tops.length - 1;
  if (hi < 0) return 0;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (layout.tops[mid]! <= y) lo = mid;
    else hi = mid - 1;
  }
  while (lo > 0 && layout.tops[lo - 1] === layout.tops[lo]) lo--;
  return lo;
}

const clampZoom = (z: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, z));

class Viewer {
  doc = $state<DocInfo | null>(null);
  zoom = $state(1);
  mode = $state<ZoomMode>("auto");
  /** Zoom used for sharp images; follows `zoom` once zooming pauses. */
  renderZoom = $state(1);
  dpr = $state(typeof window === "undefined" ? 1 : window.devicePixelRatio || 1);
  viewport = $state<Viewport>({ top: 0, left: 0, width: 0, height: 0 });

  /** Pages whose images and text are mounted. Set only after the engine knows. */
  shown = $state<Set<number>>(new Set());
  thumbsShown = $state<Set<number>>(new Set());

  texts = new SvelteMap<number, PageText>();
  search = $state<SearchState>({
    open: false,
    query: "",
    options: { matchCase: false, wholeWord: false },
    results: null,
    index: -1,
    busy: false,
    error: null,
  });

  spreads = $state<Spreads>("single");
  layout: Layout = $derived(computeLayout(this.doc, this.zoom * PX_PER_PT, this.viewport.width, this.spreads));

  currentPage = $derived(pageAt(this.layout, this.viewport.top + this.viewport.height * 0.3));

  /** Revision used in each page's image URLs. Pages an edit touched get the
   * new one; the rest keep theirs, so their cached images stay valid. */
  private baseRev = $state(0);
  private revs = new SvelteMap<number, number>();

  scroller: HTMLElement | null = null;
  /** Areas proposed for redaction (Find and Redact), drawn over the pages. */
  redactMarks = $state<RedactMarks | null>(null);
  /** A saved view to show once the next document's pages are laid out. */
  pendingView: SavedView | null = null;
  private wantedSeq = 0;
  private renderTimer: ReturnType<typeof setTimeout> | undefined;
  private textsPending = new Set<number>();
  private searchSeq = 0;

  setDoc(doc: DocInfo | null) {
    if (doc?.id === this.doc?.id) return;
    this.doc = doc;
    this.baseRev = doc?.rev ?? 0;
    this.revs.clear();
    this.mode = "auto";
    this.shown = new Set();
    this.thumbsShown = new Set();
    this.texts.clear();
    this.textsPending.clear();
    this.search = { ...this.search, results: null, index: -1, busy: false, error: null };
    if (this.scroller) {
      this.scroller.scrollTop = 0;
      this.scroller.scrollLeft = 0;
    }
    this.fit();
    if (doc && this.search.open && this.search.query) void this.runSearch();
  }

  pageRev(page: number): number {
    return this.revs.get(page) ?? this.baseRev;
  }

  /** After an edit, undo or redo: reload the pages it changed. `null` means
   * every page; the caller then passes fresh info to `replaceDoc`. */
  applyChange(rev: number, changed: number[] | null) {
    if (changed === null) {
      this.baseRev = rev;
      this.revs.clear();
      this.texts.clear();
    } else {
      for (const p of changed) {
        this.revs.set(p, rev);
        this.texts.delete(p);
      }
    }
    if (this.search.results) void this.runSearch();
  }

  /** Same document with new info: page count, sizes, file name or path may
   * have changed. Keeps the scroll position and zoom. */
  replaceDoc(doc: DocInfo) {
    if (doc.id !== this.doc?.id) return this.setDoc(doc);
    const pagesChanged = doc.pageCount !== this.doc.pageCount;
    this.doc = doc;
    if (pagesChanged) this.applyChange(doc.rev, null);
  }

  // ---- Zoom -----------------------------------------------------------------

  private fitZoom(mode: ZoomMode): number {
    const doc = this.doc;
    const el = this.scroller;
    if (!doc || !el || !doc.pages.length) return 1;
    // The widest row and the tallest, in points (one page, or a spread).
    let maxW = 0;
    let maxH = 0;
    let gaps = 0;
    for (const row of spreadRows(doc.pages.length, this.spreads)) {
      const sizes = row.pages.map((i) => doc.pages[i]!);
      maxH = Math.max(maxH, ...sizes.map((p) => p.height));
      if (this.spreads === "single") maxW = Math.max(maxW, sizes[0]!.width);
      else {
        // Both sides as wide as the widest page, around the spine.
        maxW = Math.max(maxW, ...sizes.map((p) => 2 * p.width));
        gaps = GAP;
      }
    }
    const width = (el.clientWidth - 2 * PAD - gaps) / (maxW * PX_PER_PT);
    const page = (el.clientHeight - 2 * PAD) / (maxH * PX_PER_PT);
    if (mode === "fit-page") return Math.min(width, page);
    if (mode === "fit-width") return width;
    return Math.min(width, 1.25); // auto: fit width, but no larger than 125 %
  }

  /** Reads the saved page arrangement. */
  startSpreads() {
    const saved = localStorage.getItem(SPREADS_KEY);
    if (saved === "two" || saved === "two-cover") this.spreads = saved;
  }

  /** One page per row, or facing pages; stays on the current page. */
  async setSpreads(spreads: Spreads) {
    if (spreads === this.spreads) return;
    const page = this.currentPage;
    this.spreads = spreads;
    if (spreads === "single") localStorage.removeItem(SPREADS_KEY);
    else localStorage.setItem(SPREADS_KEY, spreads);
    this.fit();
    await tick();
    this.goToPage(page);
  }

  /** Re-applies a fit mode (after opening, or when the window resizes). */
  fit() {
    if (this.mode === "custom") return;
    const z = clampZoom(this.fitZoom(this.mode));
    if (Math.abs(z - this.zoom) > 0.001) void this.applyZoom(z);
  }

  /** The view to save for the open document. */
  savedView(): SavedView {
    return { page: this.currentPage, zoomMode: this.mode, zoom: this.zoom };
  }

  /** Shows `pendingView`, if any; called once the pages are mounted. */
  async restoreView() {
    const view = this.pendingView;
    this.pendingView = null;
    const pages = this.doc?.pageCount ?? 0;
    if (!view || !this.scroller || !pages) return;
    this.mode = view.zoomMode;
    const zoom = clampZoom(view.zoomMode === "custom" ? view.zoom : this.fitZoom(view.zoomMode));
    this.zoom = zoom;
    this.renderZoom = zoom;
    await tick();
    this.goToPage(Math.min(view.page, pages - 1));
  }

  setMode(mode: Exclude<ZoomMode, "custom">) {
    this.mode = mode;
    void this.applyZoom(clampZoom(this.fitZoom(mode)));
  }

  /** Sets a zoom, keeping the point under `anchor` (viewport px) in place. */
  setZoom(zoom: number, anchor?: { x: number; y: number }) {
    this.mode = "custom";
    void this.applyZoom(clampZoom(zoom), anchor);
  }

  zoomStep(direction: 1 | -1) {
    const z = this.zoom;
    const next =
      direction > 0
        ? (ZOOM_STEPS.find((s) => s > z + 0.001) ?? MAX_ZOOM)
        : ([...ZOOM_STEPS].reverse().find((s) => s < z - 0.001) ?? MIN_ZOOM);
    this.setZoom(next);
  }

  private async applyZoom(zoom: number, anchor?: { x: number; y: number }) {
    const el = this.scroller;
    const before = this.layout;
    const ax = anchor?.x ?? (el ? el.clientWidth / 2 : 0);
    const ay = anchor?.y ?? (el ? el.clientHeight / 2 : 0);
    // Remember the anchor as a point on a page, in points.
    let page = 0;
    let fx = 0;
    let fy = 0;
    if (el && before.tops.length) {
      const cx = el.scrollLeft + ax;
      const cy = el.scrollTop + ay;
      page = pageAt(before, cy);
      fx = (cx - before.lefts[page]!) / before.scale;
      fy = (cy - before.tops[page]!) / before.scale;
    }

    this.zoom = zoom;
    this.scheduleRenderZoom();
    await tick(); // let the content resize before scrolling
    const after = this.layout;
    if (el && after.tops.length) {
      el.scrollLeft = after.lefts[page]! + fx * after.scale - ax;
      el.scrollTop = after.tops[page]! + fy * after.scale - ay;
      this.updateViewport();
    }
  }

  /** Sharp images re-render only once zooming pauses; until then they stretch. */
  private scheduleRenderZoom() {
    clearTimeout(this.renderTimer);
    this.renderTimer = setTimeout(() => (this.renderZoom = this.zoom), 180);
  }

  /** Device pixels per point for sharp images. */
  get renderScale(): number {
    return this.renderZoom * PX_PER_PT * this.dpr;
  }

  /** Whether page `i` should be drawn as tiles at the current render zoom. */
  isTiled(i: number): boolean {
    const p = this.doc?.pages[i];
    if (!p) return false;
    const s = this.renderScale;
    return this.renderZoom > TILE_ZOOM || p.width * s * p.height * s > TILE_PIXELS;
  }

  // ---- Scrolling ------------------------------------------------------------

  updateViewport() {
    const el = this.scroller;
    if (!el) return;
    const v = this.viewport;
    if (
      v.top !== el.scrollTop ||
      v.left !== el.scrollLeft ||
      v.width !== el.clientWidth ||
      v.height !== el.clientHeight
    ) {
      this.viewport = { top: el.scrollTop, left: el.scrollLeft, width: el.clientWidth, height: el.clientHeight };
    }
  }

  /** Pages within one viewport height of the visible area. */
  pagesNearViewport(): number[] {
    const { top, height } = this.viewport;
    const n = this.layout.tops.length;
    if (!n || !height) return [];
    const first = pageAt(this.layout, top - height);
    const last = pageAt(this.layout, top + 2 * height);
    const out: number[] = [];
    for (let i = first; i <= last && i < n; i++) {
      if (this.layout.tops[i]! + this.layout.heights[i]! >= top - height) out.push(i);
    }
    return out;
  }

  /** Scrolls so that page `page` is at the top, or so that `y` (points from the
   * page's top, as displayed) sits a third of the way down the viewport. */
  goToPage(page: number, y?: number, x?: number) {
    const el = this.scroller;
    const l = this.layout;
    if (!el || page < 0 || page >= l.tops.length) return;
    if (y === undefined) {
      el.scrollTop = l.tops[page]! - PAD / 2;
    } else {
      el.scrollTop = l.tops[page]! + y * l.scale - el.clientHeight / 3;
    }
    if (x !== undefined) {
      const px = l.lefts[page]! + x * l.scale;
      if (px < el.scrollLeft || px > el.scrollLeft + el.clientWidth) el.scrollLeft = px - el.clientWidth / 2;
    }
    this.updateViewport();
  }

  // ---- Which pages the engine should render ---------------------------------

  /** Tells the engine which pages are wanted *before* mounting their images,
   * so a render is never cancelled for a page that is about to show. */
  async setShown(main: number[] | null, thumbs: number[] | null) {
    const doc = this.doc;
    if (!doc) return;
    const nextMain = main ? new Set(main) : this.shown;
    const nextThumbs = thumbs ? new Set(thumbs) : this.thumbsShown;
    if (sameSet(nextMain, this.shown) && sameSet(nextThumbs, this.thumbsShown)) return;

    const seq = ++this.wantedSeq;
    const union = [...new Set([...nextMain, ...nextThumbs])];
    try {
      await viewerApi.setWantedPages(doc.id, union);
    } catch (err) {
      console.warn("set_wanted_pages failed", err);
    }
    if (seq !== this.wantedSeq || this.doc?.id !== doc.id) return;
    if (main) this.shown = nextMain;
    if (thumbs) this.thumbsShown = nextThumbs;
  }

  // ---- Page text ------------------------------------------------------------

  async loadText(page: number) {
    const doc = this.doc;
    if (!doc || this.texts.has(page) || this.textsPending.has(page)) return;
    this.textsPending.add(page);
    try {
      const text = await viewerApi.pageText(doc.id, page);
      if (this.doc?.id === doc.id) this.texts.set(page, text);
    } catch (err) {
      console.warn(`page_text ${page} failed`, err);
    } finally {
      this.textsPending.delete(page);
    }
  }

  // ---- Search ---------------------------------------------------------------

  openSearch() {
    this.search.open = true;
  }

  closeSearch() {
    this.search = { ...this.search, open: false, results: null, index: -1, busy: false, error: null };
  }

  async runSearch() {
    const doc = this.doc;
    const query = this.search.query.trim();
    const seq = ++this.searchSeq;
    if (!doc || !query) {
      this.search = { ...this.search, results: null, index: -1, busy: false, error: null };
      return;
    }
    this.search.busy = true;
    try {
      const results = await viewerApi.search(doc.id, query, { ...this.search.options });
      if (seq !== this.searchSeq || this.doc?.id !== doc.id) return;
      // Start at the first hit on or after the current page.
      const from = this.currentPage;
      const first = results.hits.findIndex((h) => h.page >= from);
      const index = results.hits.length ? (first === -1 ? 0 : first) : -1;
      this.search = { ...this.search, results, index, busy: false, error: null };
      this.revealHit();
    } catch (err) {
      if (seq === this.searchSeq) this.search = { ...this.search, busy: false, error: errorMessage(err) };
    }
  }

  stepHit(direction: 1 | -1) {
    const n = this.search.results?.hits.length ?? 0;
    if (!n) return;
    this.search.index = (this.search.index + direction + n) % n;
    this.revealHit();
  }

  /** Scrolls the current hit into view unless it already is. */
  private revealHit() {
    const results = this.search.results;
    const hit = results?.hits[this.search.index];
    const geometry = hit && results.pages[String(hit.page)];
    if (hit?.rects[0] && geometry) this.reveal(hit.page, geometry, hit.rects[0]);
  }

  /** Scrolls `rect` (PDF space) on `page` into view unless it already is. */
  reveal(page: number, geometry: PageGeometry, rect: Rect) {
    const el = this.scroller;
    if (!el) return;
    const r = viewRectOf(geometry, rect);
    const l = this.layout;
    const top = l.tops[page]! + r.y * l.scale;
    const left = l.lefts[page]! + r.x * l.scale;
    const visible =
      top >= el.scrollTop + 8 &&
      top + r.height * l.scale <= el.scrollTop + el.clientHeight - 8 &&
      left >= el.scrollLeft &&
      left + r.width * l.scale <= el.scrollLeft + el.clientWidth;
    if (!visible) this.goToPage(page, r.y, r.x);
  }
}


function sameSet(a: Set<number>, b: Set<number>): boolean {
  if (a.size !== b.size) return false;
  for (const x of a) if (!b.has(x)) return false;
  return true;
}

export const viewer = new Viewer();
