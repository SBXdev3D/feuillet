// Crop Pages: a box dragged on the current page, applied as margins to one
// page, a range or every page; or white margins trimmed on each page; or
// the whole page shown again. Every crop can be undone.

import { cropApi, type Crop, type PageGeometry, type Rect, type ViewRect } from "./api";
import { viewer } from "./viewer.svelte";
import { editor } from "./editor.svelte";
import { parsePageRanges } from "./ranges";
import { t, tn } from "./i18n.svelte";
import { toView, viewRectToPdf } from "./geometry";

export type CropScope = "page" | "all" | "range";

/** Points of white kept around the content when trimming. */
export const TRIM_PADDING = 6;
/** Smallest side of the box, in points (the engine's MIN_CROPPED). */
export const MIN_SIDE = 18;

class CropTool {
  active = $state(false);
  page = $state(0);
  geometry = $state<PageGeometry | null>(null);
  /** The page's full size (MediaBox), in PDF space. */
  media = $state<Rect | null>(null);
  /** The box, in view points on `page`. */
  rect = $state<ViewRect>({ x: 0, y: 0, width: 0, height: 0 });
  scope = $state<CropScope>("page");
  range = $state("");

  async start(page = viewer.currentPage) {
    const doc = viewer.doc;
    if (!doc) return;
    await editor.settle();
    const { geometry: g, media } = await cropApi.boxes(doc.id, page);
    this.page = page;
    this.geometry = g;
    this.media = media;
    this.range = `${page + 1}-${doc.pageCount}`;
    // Start from the content with a little white, or the whole page.
    const content = await cropApi.contentBox(doc.id, page).catch(() => null);
    const whole = { x: 0, y: 0, width: g.width, height: g.height };
    if (content) {
      const v = toView(g, content);
      const pad = TRIM_PADDING;
      const x = Math.max(0, v.x - pad);
      const y = Math.max(0, v.y - pad);
      this.rect = { x, y, width: Math.min(g.width, v.x + v.width + pad) - x, height: Math.min(g.height, v.y + v.height + pad) - y };
    } else {
      this.rect = whole;
    }
    this.active = true;
  }

  stop() {
    this.active = false;
    this.geometry = null;
  }

  /** The chosen pages, or an error message. */
  pages(): number[] | string {
    const count = viewer.doc?.pageCount ?? 0;
    if (this.scope === "page") return [this.page];
    if (this.scope === "all") return [...Array(count).keys()];
    return parsePageRanges(this.range, count);
  }

  /** The box as margins from the page's full size, in PDF space. */
  margins(): Crop | null {
    const g = this.geometry;
    const c = this.media;
    if (!g || !c) return null;
    const r = viewRectToPdf(g, this.rect);
    const m = (n: number) => Math.max(0, Math.round(n * 100) / 100);
    return { kind: "margins", left: m(r.left - c.left), bottom: m(r.bottom - c.bottom), right: m(c.right - r.right), top: m(c.top - r.top) };
  }

  async apply(how: "box" | "trim" | "reset") {
    const pages = this.pages();
    if (typeof pages === "string") {
      editor.error = pages;
      return;
    }
    const crop: Crop | null = how === "box" ? this.margins() : how === "trim" ? { kind: "trim", padding: TRIM_PADDING } : { kind: "reset" };
    if (!crop) return;
    const done = await editor.run(async (doc) => {
      const state = await cropApi.crop(doc, pages, crop);
      await editor.apply(state);
      return true;
    });
    if (done) {
      editor.notice =
        how === "reset"
          ? tn(pages.length, "Showing the whole of {n} page.", "Showing the whole of {n} pages.")
          : how === "trim"
            ? tn(pages.length, "Trimmed the white margins of {n} page.", "Trimmed the white margins of {n} pages.")
            : tn(pages.length, "Cropped {n} page.", "Cropped {n} pages.");
      this.stop();
    }
  }

  /** Label for the scope menu. */
  scopeLabel(s: CropScope): string {
    return s === "page" ? t("This page") : s === "all" ? t("All pages") : t("Some pages");
  }
}

export const crop = new CropTool();
