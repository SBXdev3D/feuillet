// Typed wrappers around the Rust commands. Mirrors feuillet-core's types.
// All sizes are PDF points (1/72 inch).

import { invoke } from "@tauri-apps/api/core";

export type DocId = number;

export interface PageSize {
  width: number;
  height: number;
}

export interface Metadata {
  title: string | null;
  author: string | null;
  subject: string | null;
  keywords: string | null;
  creator: string | null;
  producer: string | null;
  /** ISO 8601 when it parsed, otherwise the raw PDF date. */
  created: string | null;
  modified: string | null;
}

export interface DocInfo {
  id: DocId;
  path: string | null;
  fileName: string | null;
  rev: number;
  pdfVersion: string | null;
  pageCount: number;
  pages: PageSize[];
  metadata: Metadata;
  hasOutline: boolean;
}

export interface OutlineItem {
  title: string;
  /** 0-based page index, or null when the bookmark has no page target. */
  page: number | null;
  children: OutlineItem[];
}

export type ErrorKind =
  | "pdfiumLoad"
  | "engineAlreadyStarted"
  | "engineStopped"
  | "jobFailed"
  | "passwordRequired"
  | "wrongPassword"
  | "invalidPdf"
  | "unknownDocument"
  | "io"
  | "pdfium";

export interface CoreError {
  kind: ErrorKind;
  message: string;
}

export function isCoreError(err: unknown): err is CoreError {
  return typeof err === "object" && err !== null && "kind" in err && "message" in err;
}

export function errorMessage(err: unknown): string {
  if (isCoreError(err)) return err.message;
  if (err instanceof Error) return err.message;
  return String(err);
}

export const api = {
  open: (path: string, password?: string) => invoke<DocInfo>("open", { path, password: password ?? null }),
  close: (doc: DocId) => invoke<void>("close", { doc }),
  info: (doc: DocId) => invoke<DocInfo>("info", { doc }),
  outline: (doc: DocId) => invoke<OutlineItem[]>("outline", { doc }),
  launchFiles: () => invoke<string[]>("launch_files"),
};

// ---- Viewer (Phase 2) -------------------------------------------------------

/** Rectangle in PDF space: points, origin bottom-left of the unrotated page. */
export interface Rect {
  left: number;
  bottom: number;
  right: number;
  top: number;
}

export interface PageGeometry {
  /** Displayed size in points, after rotation. */
  width: number;
  height: number;
  rotation: 0 | 90 | 180 | 270;
  crop: Rect;
}

export interface TextRun {
  text: string;
  rect: Rect;
}

export interface PageText {
  page: number;
  geometry: PageGeometry;
  runs: TextRun[];
}

export interface SearchOptions {
  matchCase: boolean;
  wholeWord: boolean;
}

export interface SearchHit {
  page: number;
  rects: Rect[];
}

export interface SearchResults {
  hits: SearchHit[];
  /** Keyed by page index (as a string, JSON-style). */
  pages: Record<string, PageGeometry>;
  truncated: boolean;
}

export const viewerApi = {
  pageText: (doc: DocId, page: number) => invoke<PageText>("page_text", { doc, page }),
  search: (doc: DocId, query: string, options: SearchOptions) =>
    invoke<SearchResults>("search", { doc, query, options }),
  setWantedPages: (doc: DocId, pages: number[] | null) => invoke<void>("set_wanted_pages", { doc, pages }),
};

/** Device pixels per side of a tile; must match feuillet-core's TILE_SIZE. */
export const TILE_SIZE = 512;
/** Scale of the quick first pass; must match feuillet-core's PREVIEW_SCALE. */
export const PREVIEW_SCALE = 0.5;

// macOS and Linux webviews use the custom scheme directly; WebView2 on
// Windows maps it to http://feuillet.localhost.
const IMAGE_BASE = /Windows/.test(navigator.userAgent) ? "http://feuillet.localhost" : "feuillet://localhost";

export interface ImageRequest {
  doc: DocId;
  page: number;
  rev: number;
  /** Device pixels per PDF point. */
  scale: number;
  tile?: { x: number; y: number };
  preview?: boolean;
  retry?: number;
}

export function pageImageUrl(r: ImageRequest): string {
  let url = `${IMAGE_BASE}/doc/${r.doc}/page/${r.page}?scale=${r.scale.toFixed(3)}&rev=${r.rev}`;
  if (r.tile) url += `&tx=${r.tile.x}&ty=${r.tile.y}`;
  if (r.preview) url += "&preview=1";
  if (r.retry) url += `&retry=${r.retry}`;
  return url;
}
