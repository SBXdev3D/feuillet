// Measure: distances, perimeters and areas clicked out on a page, saved as
// annotations that show their value. The scale comes from what the user
// set by measuring a known length, else from the page's own viewports
// (CAD drawings), else the paper at actual size.

import { measureApi, type MeasureMode, type PageScale, type Point, type Scale } from "./api";
import { editor } from "./editor.svelte";
import { i18n, t } from "./i18n.svelte";
import { viewer } from "./viewer.svelte";

export type MeasureTool = MeasureMode | "calibrate";

/** Units for the paper at actual size, per PDF point. */
export const PAPER_UNITS: Record<string, number> = { mm: 25.4 / 72, cm: 2.54 / 72, in: 1 / 72, pt: 1 };
/** Units a known length can be given in. */
export const UNITS = ["mm", "cm", "m", "km", "in", "ft", "yd", "mi", "pt"];

const COLOR = "#e5484d";

class Measure {
  active = $state(false);
  tool = $state<MeasureTool>("distance");
  /** The points clicked so far, on `page`, in PDF space. */
  points = $state<Point[]>([]);
  page = $state<number | null>(null);
  /** Where the pointer is, for the live line. */
  hover = $state<Point | null>(null);
  /** The scale the user set for this document, by measuring a known length. */
  custom = $state<Scale | null>(null);
  /** The paper unit when there is no other scale. */
  paperUnit = $state(localStorage.getItem("feuillet.measureUnit") ?? "mm");
  /** Viewport scales of the pages seen, by page. */
  private viewports = new Map<number, PageScale[]>();
  viewportsVersion = $state(0);
  /** A known length clicked out, waiting for its real size. */
  calibrating = $state<number | null>(null);
  private doc: number | null = null;

  start(tool: MeasureTool = this.tool) {
    if (!viewer.doc) return;
    if (this.doc !== viewer.doc.id) {
      this.doc = viewer.doc.id;
      this.custom = null;
      this.viewports.clear();
    }
    this.tool = tool;
    this.reset();
    editor.setTool("select");
    editor.selected = null;
    this.active = true;
    void this.loadScales(viewer.currentPage);
  }

  stop() {
    this.active = false;
    this.reset();
  }

  /** Forgets the document: its scale and viewports. */
  forget() {
    this.stop();
    this.doc = null;
    this.custom = null;
    this.viewports.clear();
  }

  reset() {
    this.points = [];
    this.page = null;
    this.hover = null;
    this.calibrating = null;
  }

  use(tool: MeasureTool) {
    this.tool = tool;
    this.reset();
  }

  async loadScales(page: number) {
    const doc = viewer.doc;
    if (!doc || this.viewports.has(page)) return;
    this.viewports.set(page, []);
    const scales = await measureApi.pageScales(doc.id, page).catch(() => []);
    this.viewports.set(page, scales);
    this.viewportsVersion++;
  }

  /** The viewport of `page` that holds `at`, if the page declares one. */
  viewportAt(page: number, at: Point | undefined): PageScale | null {
    void this.viewportsVersion;
    const list = this.viewports.get(page) ?? [];
    if (!at) return list[0] ?? null;
    // Smallest first, so a detail inside a plan wins.
    return [...list].reverse().find((v) => at.x >= v.rect.left && at.x <= v.rect.right && at.y >= v.rect.bottom && at.y <= v.rect.top) ?? null;
  }

  /** The scale for a measurement starting at `at` on `page`. */
  scaleFor(page: number, at?: Point): Scale {
    if (this.custom) return this.custom;
    const vp = this.viewportAt(page, at);
    if (vp) return vp.scale;
    return { factor: PAPER_UNITS[this.paperUnit] ?? PAPER_UNITS.mm!, unit: this.paperUnit };
  }

  /** Where the scale comes from, for the bar. */
  describe(page: number): string {
    if (this.custom) return t("Scale set from a known length ({unit})", { unit: this.custom.unit });
    const vp = this.viewportAt(page, this.points[0]);
    if (vp) return vp.ratio ? t("Scale from the drawing: {ratio}", { ratio: vp.ratio }) : t("Scale from the drawing ({unit})", { unit: vp.scale.unit });
    return t("Actual size");
  }

  setPaperUnit(unit: string) {
    this.paperUnit = unit;
    localStorage.setItem("feuillet.measureUnit", unit);
  }

  /** Points needed before a measurement finishes on its own. */
  private get fixed(): number | null {
    return this.tool === "distance" || this.tool === "calibrate" ? 2 : null;
  }

  /** A click on `page` at `p` (PDF space). */
  click(page: number, p: Point) {
    if (this.calibrating !== null) return;
    if (this.page !== null && this.page !== page) this.reset();
    this.page = page;
    void this.loadScales(page);
    this.points = [...this.points, p];
    if (this.fixed && this.points.length >= this.fixed) void this.finish();
  }

  /** Removes the last point. */
  undoPoint() {
    this.points = this.points.slice(0, -1);
    if (!this.points.length) this.page = null;
  }

  /** Whether the points so far make a measurement. */
  get ready(): boolean {
    const n = this.points.length;
    return this.tool === "area" ? n >= 3 : n >= 2;
  }

  /** Saves the measurement (or, calibrating, asks for the length). */
  async finish() {
    const page = this.page;
    if (page === null || !this.ready) return;
    const points = this.points;
    if (this.tool === "calibrate") {
      this.calibrating = Math.hypot(points[1]!.x - points[0]!.x, points[1]!.y - points[0]!.y);
      return;
    }
    const mode = this.tool;
    const scale = this.scaleFor(page, points[0]);
    this.reset();
    await editor.add(page, { kind: "measure", mode, points, scale, color: COLOR, width: 1.5, comma: i18n.locale === "fr" }, false);
  }

  /** The known length the calibration line stands for. */
  calibrate(length: number, unit: string) {
    const pts = this.calibrating;
    if (pts === null || !(length > 0) || pts < 1) return;
    this.custom = { factor: length / pts, unit };
    this.calibrating = null;
    this.reset();
    this.tool = "distance";
    editor.notice = t("Scale set: measurements on this document now use {unit}.", { unit });
  }

  /** Back to the drawing's own scale or the paper. */
  clearScale() {
    this.custom = null;
  }

  /** What the points so far measure, for the live readout. */
  live(page: number): string | null {
    const pts = this.hover && this.page === page ? [...this.points, this.hover] : this.points;
    if (this.page !== page || pts.length < 2) return null;
    const scale = this.scaleFor(page, pts[0]);
    const mode: MeasureMode = this.tool === "area" ? "area" : this.tool === "perimeter" ? "perimeter" : "distance";
    let v = 0;
    if (mode === "area") {
      if (pts.length < 3) return null;
      let twice = 0;
      pts.forEach((a, i) => {
        const b = pts[(i + 1) % pts.length]!;
        twice += a.x * b.y - b.x * a.y;
      });
      v = (Math.abs(twice) / 2) * scale.factor * scale.factor;
    } else {
      for (let i = 1; i < pts.length; i++) v += Math.hypot(pts[i]!.x - pts[i - 1]!.x, pts[i]!.y - pts[i - 1]!.y);
      v *= scale.factor;
    }
    if (this.tool === "calibrate") return t("Known length");
    return formatMeasure(mode, v, scale.unit);
  }
}

/** As feuillet-core's format_measure. */
export function formatMeasure(mode: MeasureMode, value: number, unit: string): string {
  const decimals = value >= 100 ? 1 : value >= 10 ? 2 : 3;
  let n = value.toFixed(decimals);
  if (i18n.locale === "fr") n = n.replace(".", ",");
  return mode === "area" ? `${n} ${unit}²` : `${n} ${unit}`;
}

export const measure = new Measure();
