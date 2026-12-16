// Mirrors feuillet-core's geometry.rs. "View space" is points from the top-left
// of the page as displayed (cropped and rotated); multiply by the zoom for CSS px.

import type { PageGeometry, Point, Rect } from "./api";

export interface ViewRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** PDF space → view space, ignoring rotation (for layers that rotate as a whole). */
export function toUnrotated(g: PageGeometry, r: Rect): ViewRect {
  const c = g.crop;
  return {
    x: Math.min(r.left, r.right) - c.left,
    y: c.top - Math.max(r.top, r.bottom),
    width: Math.abs(r.right - r.left),
    height: Math.abs(r.top - r.bottom),
  };
}

/** Size of the page before rotation, in points. */
export function unrotatedSize(g: PageGeometry): { width: number; height: number } {
  return { width: Math.abs(g.crop.right - g.crop.left), height: Math.abs(g.crop.top - g.crop.bottom) };
}

/**
 * CSS transform that turns a layer laid out in unrotated page space (top-left
 * origin, `zoom` CSS px per point) into the page as displayed.
 */
export function rotationTransform(g: PageGeometry, zoom: number): string {
  const { width, height } = unrotatedSize(g);
  const w = width * zoom;
  const h = height * zoom;
  switch (g.rotation) {
    case 90:
      return `translate(${h}px, 0) rotate(90deg)`;
    case 180:
      return `translate(${w}px, ${h}px) rotate(180deg)`;
    case 270:
      return `translate(0, ${w}px) rotate(270deg)`;
    default:
      return "none";
  }
}

/** PDF space → view space with rotation, for one rectangle. */
export function toView(g: PageGeometry, r: Rect): ViewRect {
  const u = toUnrotated(g, r);
  const { width: w, height: h } = unrotatedSize(g);
  switch (g.rotation) {
    case 90:
      return { x: h - u.y - u.height, y: u.x, width: u.height, height: u.width };
    case 180:
      return { x: w - u.x - u.width, y: h - u.y - u.height, width: u.width, height: u.height };
    case 270:
      return { x: u.y, y: w - u.x - u.width, width: u.height, height: u.width };
    default:
      return u;
  }
}

/** View space → PDF space, for one point. Mirrors `PageGeometry::to_pdf`. */
export function fromView(g: PageGeometry, vx: number, vy: number): Point {
  const c = g.crop;
  const w = c.right - c.left;
  const h = c.top - c.bottom;
  let u = vx;
  let v = vy;
  if (g.rotation === 90) [u, v] = [vy, h - vx];
  else if (g.rotation === 180) [u, v] = [w - vx, h - vy];
  else if (g.rotation === 270) [u, v] = [w - vy, vx];
  return { x: u + c.left, y: c.top - v };
}

/** View space → PDF space, for one rectangle. */
export function viewRectToPdf(g: PageGeometry, r: ViewRect): Rect {
  const a = fromView(g, r.x, r.y);
  const b = fromView(g, r.x + r.width, r.y + r.height);
  return {
    left: Math.min(a.x, b.x),
    bottom: Math.min(a.y, b.y),
    right: Math.max(a.x, b.x),
    top: Math.max(a.y, b.y),
  };
}

/** PDF space → view space, for one point. */
export function pointToView(g: PageGeometry, p: Point): { x: number; y: number } {
  const r = toView(g, { left: p.x, bottom: p.y, right: p.x, top: p.y });
  return { x: r.x, y: r.y };
}
