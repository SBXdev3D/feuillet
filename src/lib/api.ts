// Typed wrappers around the Rust commands. Mirrors feuillet-core's types.
// All sizes are PDF points (1/72 inch).

import { t, tn } from "./i18n.svelte";
import { invoke } from "@tauri-apps/api/core";

export type DocId = number;

export type ChangeKind = "inserted" | "deleted" | "replaced" | "visual" | "pageAdded" | "pageRemoved";
/** An area in view space: points from the top left of the page as shown. */
export interface PageArea {
  page: number;
  rect: ViewRect;
}
export interface ChangeSide {
  page: number;
  text: string;
  areas: PageArea[];
}
export interface Change {
  kind: ChangeKind;
  old: ChangeSide | null;
  new: ChangeSide | null;
}
export interface Comparison {
  oldPages: number;
  newPages: number;
  /** [old page, new page] compared with each other. */
  pairs: [number, number][];
  changes: Change[];
  /** Too different to compare word by word everywhere. */
  coarse: boolean;
}
export interface CompareProgress {
  done: number;
  total: number;
}

/** One PDF/A-2b requirement the document does not meet. */
export interface PdfaIssue {
  id: string;
  message: string;
  /** Whether converting fixes it. */
  fixable: boolean;
}
export interface PdfaReport {
  /** The part and conformance the file claims, such as "2B". */
  claimed: string | null;
  issues: PdfaIssue[];
}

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
  /** Unsaved changes. */
  dirty: boolean;
  canUndo: boolean;
  canRedo: boolean;
  /** Set when the file was damaged and had to be repaired to open: how many
   * pages could be read. */
  repaired: number | null;
  /** The language the document declares (/Lang), such as "ja" or "en-US". */
  language: string | null;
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
  | "pageOutOfRange"
  | "invalidRequest"
  | "missingGlyphs"
  | "unremovable"
  | "cancelled"
  | "io"
  | "pdfium";

export interface CoreError {
  kind: ErrorKind;
  message: string;
  /** The values in the message, so it can be worded in the interface's
   * language (for pageOutOfRange, missingGlyphs and unremovable). */
  params?: Record<string, string | number>;
}

export function isCoreError(err: unknown): err is CoreError {
  return typeof err === "object" && err !== null && "kind" in err && "message" in err;
}

/** Engine errors whose wording is fixed, shown in the interface's language.
 * Others carry details and keep the engine's English. ("cancelled" is
 * compared by callers, so it stays as is.) */
const FIXED_ERRORS: Partial<Record<ErrorKind, string>> = {
  engineStopped: "the PDF engine has stopped",
  jobFailed: "an engine job failed unexpectedly",
  passwordRequired: "this document needs a password",
  wrongPassword: "the password is not correct",
  invalidPdf: "this file is not a PDF or is too damaged to open",
};

/** Engine errors with values, worded from their `params`. */
function detailedMessage(err: CoreError): string | null {
  const p = err.params ?? {};
  switch (err.kind) {
    case "pageOutOfRange":
      return t("page {page} does not exist (the document has {count} pages)", p);
    case "missingGlyphs":
      return t("the text's font has no {chars}; replace the text in a system font instead", p);
    case "unremovable":
      if (p.reason === "characters")
        return tn(
          Number(p.count),
          "{n} character under the box is drawn in a way Feuillet cannot remove; nothing was redacted",
          "{n} characters under the box are drawn in a way Feuillet cannot remove; nothing was redacted",
        );
      if (p.reason === "formField") return t("a form field under the box could not be removed; nothing was redacted");
      if (p.reason === "nestedText") return t("some text under the box is drawn in a way Feuillet cannot remove");
      return null;
    default:
      return null;
  }
}

export function errorMessage(err: unknown): string {
  if (isCoreError(err)) {
    const fixed = FIXED_ERRORS[err.kind];
    return fixed ? t(fixed) : (detailedMessage(err) ?? err.message);
  }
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

/** A recently opened file and the view it was left at. */
export interface RecentFile {
  path: string;
  /** Zero-based page. */
  page: number;
  zoomMode: "auto" | "fit-width" | "fit-page" | "custom";
  /** Used when `zoomMode` is "custom". */
  zoom: number;
  /** Seconds since 1970; set by the app. */
  openedAt: number;
}

export const recentApi = {
  list: () => invoke<RecentFile[]>("recent_files"),
  view: (path: string) => invoke<RecentFile | null>("recent_view", { path }),
  remember: (entry: RecentFile) => invoke<void>("remember_file", { entry }),
  /** Forgets `path`, or every file. */
  forget: (path?: string) => invoke<void>("forget_recent", { path: path ?? null }),
};

// ---- Viewer (Phase 2) -------------------------------------------------------

/** Rectangle in PDF space: points, origin bottom-left of the unrotated page. */
export interface Rect {
  left: number;
  bottom: number;
  right: number;
  top: number;
}

/** A box on the page as shown: from its top-left corner, in points. */
export interface ViewRect {
  x: number;
  y: number;
  width: number;
  height: number;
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

/** One word with its box in view space, in reading order. */
export interface WordBox {
  text: string;
  rect: ViewRect;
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
  pageWords: (doc: DocId, page: number) => invoke<WordBox[]>("page_words", { doc, page }),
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
  /** Reading colours; normal when left out. */
  colors?: "normal" | "dark" | "sepia";
}

export function pageImageUrl(r: ImageRequest): string {
  let url = `${IMAGE_BASE}/doc/${r.doc}/page/${r.page}?scale=${r.scale.toFixed(3)}&rev=${r.rev}`;
  if (r.tile) url += `&tx=${r.tile.x}&ty=${r.tile.y}`;
  if (r.preview) url += "&preview=1";
  if (r.colors && r.colors !== "normal") url += `&colors=${r.colors}`;
  if (r.retry) url += `&retry=${r.retry}`;
  return url;
}

// ---- Editing (Phase 3) ------------------------------------------------------

/** "#rrggbb" */
export type Color = string;

/** A point in PDF space. */
export interface Point {
  x: number;
  y: number;
}

export type MarkupStyle = "highlight" | "underline" | "strikeOut" | "squiggly";
export type ShapeKind = "square" | "circle";

/** Everything needed to build one annotation; mirrors feuillet-core's AnnotSpec. */
export type AnnotSpec =
  | { kind: "markup"; style: MarkupStyle; quads: Rect[]; color: Color }
  | { kind: "note"; at: Point; text: string; color: Color }
  | { kind: "textBox"; at: Point; text: string; size: number; color: Color; rotation?: number }
  | { kind: "ink"; strokes: Point[][]; color: Color; width: number }
  | { kind: "shape"; shape: ShapeKind; rect: Rect; color: Color; width: number }
  | { kind: "arrow"; from: Point; to: Point; color: Color; width: number }
  | { kind: "stamp"; label: string; at: Point; size: number; color: Color; rotation?: number }
  | { kind: "signature"; rect: Rect }
  | {
      kind: "measure";
      mode: MeasureMode;
      points: Point[];
      scale: Scale;
      color: Color;
      width: number;
      comma?: boolean;
      /** Worked out by the engine. */
      value?: number;
      label?: string;
      rotation?: number;
    };

export type MeasureMode = "distance" | "perimeter" | "area";
/** Real units per PDF point. */
export interface Scale {
  factor: number;
  unit: string;
}
export interface PageScale {
  rect: Rect;
  scale: Scale;
  ratio: string | null;
  name: string | null;
}

export type AnnotEdit =
  | { op: "replace"; spec: AnnotSpec }
  | { op: "move"; dx: number; dy: number }
  | { op: "setText"; text: string };

export type AnnotKind =
  | MarkupStyle
  | "note"
  | "textBox"
  | "ink"
  | ShapeKind
  | "arrow"
  | "freeText"
  | "stamp"
  | "signature"
  | "measure"
  | "line"
  | "other";

/** A field to create; mirrors feuillet-core's NewField. */
export type NewField =
  | { kind: "text"; multiline: boolean }
  | { kind: "checkbox" }
  | { kind: "comboBox"; options: string[]; editable: boolean }
  | { kind: "listBox"; options: string[] };

export interface FieldSpec {
  name: string;
  field: NewField;
  required: boolean;
}

export interface IdSummary {
  name: string;
  issuer: string;
  email: string | null;
  validUntil: string;
  selfSigned: boolean;
}

export interface SignOptions {
  page: number;
  /** The visible signature's box on the page as shown; null for invisible. */
  rect: ViewRect | null;
  reason: string | null;
  location: string | null;
  contact: string | null;
  /** The visible signature's lines, with {name}, {date} and {reason} left
   * for the engine to fill; English when absent. */
  labels?: { signedBy: string; date: string; reason: string };
}

export interface SignatureInfo {
  field: string;
  page: number | null;
  status: "valid" | "invalid" | "unknown";
  problem: string | null;
  signer: string | null;
  issuer: string | null;
  selfSigned: boolean;
  time: string | null;
  reason: string | null;
  location: string | null;
  contact: string | null;
  format: string;
  changedAfter: boolean;
  certificateExpired: boolean;
}

export interface OcrProgress {
  stage: "download" | "recognize";
  done: number;
  total: number;
  page: number | null;
}

export interface OcrReport {
  pages: number;
  skipped: number;
  words: number;
  state: DocState | null;
}

export type LinkTarget = { kind: "page"; page: number } | { kind: "uri"; uri: string } | { kind: "other" };

export interface Link {
  index: number;
  rect: Rect;
  target: LinkTarget;
}

export interface PageLinks {
  page: number;
  geometry: PageGeometry;
  links: Link[];
}

/** A bookmark to write; `source` is its position in the outline as read. */
export interface Bookmark {
  title: string;
  page: number | null;
  source?: number[] | null;
  keepTarget?: boolean;
  children: Bookmark[];
}

export interface Annotation {
  /** Position in the page's list; changes after edits, so list again. */
  index: number;
  kind: AnnotKind;
  subtype: string;
  rect: Rect;
  color: Color | null;
  contents: string | null;
  /** Who wrote it, when the file says. */
  author: string | null;
  /** The annotation on the same page it replies to. */
  replyTo: number | null;
  modified: string | null;
  /** Present on annotations made in Feuillet. */
  spec: AnnotSpec | null;
}

export interface PageAnnotations {
  page: number;
  geometry: PageGeometry;
  annotations: Annotation[];
}

export interface DocState {
  rev: number;
  /** Pages whose images changed; null means all of them (fetch info again). */
  changed: number[] | null;
  dirty: boolean;
  canUndo: boolean;
  canRedo: boolean;
}

export interface Edited<T> {
  state: DocState;
  value: T;
}

/** A file embedded in the document. */
export interface Attachment {
  /** Position in the document's list; changes when files are added or removed. */
  index: number;
  name: string;
  description: string | null;
  size: number;
  /** ISO 8601. */
  created: string | null;
  modified: string | null;
}

/** What opening an attachment did: a PDF to open in a tab, a file handed to
 * its app, or a file that could run, which is only offered for saving. */
export type OpenedAttachment = { kind: "pdf"; path: string } | { kind: "external" } | { kind: "refused" };

export const attachmentApi = {
  list: (doc: DocId) => invoke<Attachment[]>("attachments", { doc }),
  save: (doc: DocId, index: number, path: string) => invoke<void>("save_attachment", { doc, index, path }),
  add: (doc: DocId, path: string) => invoke<Edited<Attachment>>("add_attachment", { doc, path }),
  remove: (doc: DocId, index: number) => invoke<DocState>("delete_attachment", { doc, index }),
  open: (doc: DocId, index: number) => invoke<OpenedAttachment>("open_attachment", { doc, index }),
};

export const editApi = {
  listAnnots: (doc: DocId, page: number) => invoke<PageAnnotations>("list_annots", { doc, page }),
  allAnnots: (doc: DocId) => invoke<PageAnnotations[]>("all_annots", { doc }),
  addAnnot: (doc: DocId, page: number, spec: AnnotSpec) => invoke<Edited<number>>("add_annot", { doc, page, spec }),
  addSignature: (doc: DocId, page: number, rect: Rect, image: number[]) =>
    invoke<Edited<number>>("add_signature", { doc, page, rect, image }),
  setOutline: (doc: DocId, items: Bookmark[]) => invoke<DocState>("set_outline", { doc, items }),
  links: (doc: DocId, page: number) => invoke<PageLinks>("links", { doc, page }),
  addField: (doc: DocId, page: number, rect: Rect, spec: FieldSpec) => invoke<DocState>("add_field", { doc, page, rect, spec }),
  updateField: (doc: DocId, name: string, spec: FieldSpec) => invoke<DocState>("update_field", { doc, name, spec }),
  deleteField: (doc: DocId, name: string) => invoke<DocState>("delete_field", { doc, name }),
  compare: (old: DocId, newDoc: DocId) => invoke<Comparison>("compare_documents", { old, new: newDoc }),
  compareCancel: () => invoke<void>("compare_cancel"),
  pdfaCheck: (doc: DocId) => invoke<PdfaReport>("pdfa_check", { doc }),
  pdfaConvert: (doc: DocId) => invoke<Edited<PdfaReport>>("pdfa_convert", { doc }),
  addLink: (doc: DocId, page: number, rect: Rect, target: LinkTarget) =>
    invoke<Edited<number>>("add_link", { doc, page, rect, target }),
  updateLink: (doc: DocId, page: number, index: number, rect: Rect | null, target: LinkTarget | null) =>
    invoke<DocState>("update_link", { doc, page, index, rect, target }),
  deleteLink: (doc: DocId, page: number, index: number) => invoke<DocState>("delete_link", { doc, page, index }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  print: (doc: DocId, pages: number[], annotations: boolean, title: string, to: string | null = null) =>
    invoke<"panel" | "viewer">("print", { doc, pages, annotations, title, to }),
  digitalIdLast: () => invoke<string | null>("digital_id_last"),
  digitalIdInfo: (path: string, password: string) => invoke<IdSummary>("digital_id_info", { path, password }),
  digitalIdCreate: (path: string, name: string, email: string | null, password: string) =>
    invoke<IdSummary>("digital_id_create", { path, name, email, password }),
  signDocument: (doc: DocId, idPath: string, password: string, options: SignOptions, outPath: string) =>
    invoke<void>("sign_document", { doc, idPath, password, options, outPath }),
  signatures: (doc: DocId) => invoke<SignatureInfo[]>("signatures", { doc }),
  ocrStatus: () => invoke<{ installed: boolean; bytes: number; languages: string[] }>("ocr_status"),
  ocrDownload: () => invoke<void>("ocr_download"),
  /** `language` reads with the system's engine; null uses the downloaded Latin models. */
  ocrRun: (doc: DocId, pages: number[], skipText: boolean, language: string | null = null) =>
    invoke<OcrReport>("ocr_run", { doc, pages, skipText, language }),
  ocrCancel: () => invoke<void>("ocr_cancel"),
  flatten: (doc: DocId, pages: number[]) => invoke<Edited<number>>("flatten", { doc, pages }),
  addReply: (doc: DocId, page: number, parent: number, text: string) =>
    invoke<Edited<number>>("add_reply", { doc, page, parent, text }),
  setAuthor: (author: string | null) => invoke<void>("set_author", { author }),
  userName: () => invoke<string | null>("user_name"),
  writeTextFile: (path: string, text: string) => invoke<void>("write_text_file", { path, text }),
  savedSignature: () => invoke<number[] | null>("saved_signature"),
  saveSignature: (image: number[]) => invoke<void>("save_signature", { image }),
  forgetSignature: () => invoke<void>("forget_signature"),
  readImageFile: (path: string) => invoke<number[]>("read_image_file", { path }),
  updateAnnot: (doc: DocId, page: number, index: number, edit: AnnotEdit) =>
    invoke<Edited<number>>("update_annot", { doc, page, index, edit }),
  deleteAnnot: (doc: DocId, page: number, index: number) =>
    invoke<Edited<null>>("delete_annot", { doc, page, index }),
  undo: (doc: DocId) => invoke<DocState>("undo", { doc }),
  redo: (doc: DocId) => invoke<DocState>("redo", { doc }),
  save: (doc: DocId) => invoke<DocState>("save", { doc }),
  saveAs: (doc: DocId, path: string) => invoke<DocInfo>("save_as", { doc, path }),
};

// ---- Forms and page operations ---------------------------------------------------

export type FieldKind = "text" | "checkbox" | "radio" | "comboBox" | "listBox" | "button" | "signature" | "unknown";

export interface Widget {
  page: number;
  index: number;
  rect: Rect;
  exportValue: string | null;
  checked: boolean;
}

export interface FormField {
  name: string;
  kind: FieldKind;
  value: string | null;
  options: string[];
  readOnly: boolean;
  required: boolean;
  multiline: boolean;
  password: boolean;
  editable: boolean;
  widgets: Widget[];
}

export interface FormFields {
  fields: FormField[];
  /** Geometry of the pages that have fields, keyed by page index. */
  pages: Record<string, PageGeometry>;
}

export type FieldValue =
  | { kind: "text"; text: string }
  | { kind: "checked"; checked: boolean }
  | { kind: "choice"; value: string };

export interface BlankPage {
  width: number;
  height: number;
}

export const formApi = {
  fields: (doc: DocId) => invoke<FormFields>("form_fields", { doc }),
  setField: (doc: DocId, name: string, value: FieldValue) => invoke<Edited<null>>("set_field", { doc, name, value }),
};

export const pageApi = {
  rotate: (doc: DocId, pages: number[], degrees: number) => invoke<DocState>("rotate_pages", { doc, pages, degrees }),
  remove: (doc: DocId, pages: number[]) => invoke<DocState>("delete_pages", { doc, pages }),
  insertBlank: (doc: DocId, at: number, size: BlankPage | null = null) =>
    invoke<DocState>("insert_blank", { doc, at, size }),
  reorder: (doc: DocId, order: number[]) => invoke<DocState>("reorder_pages", { doc, order }),
  merge: (doc: DocId, path: string, at: number, password: string | null = null) =>
    invoke<DocState>("merge", { doc, path, at, password }),
  extract: (doc: DocId, pages: number[], path: string) => invoke<null>("extract", { doc, pages, path }),
};

// ---- Content editing ------------------------------------------------------------

export interface ContentObject {
  /** Index in the page's object list; changes after edits. */
  index: number;
  kind: "text" | "image";
  rect: Rect;
  text: string | null;
  font: string | null;
  size: number | null;
  color: Color | null;
  pixels: [number, number] | null;
}

export interface PageContent {
  page: number;
  geometry: PageGeometry;
  objects: ContentObject[];
}

export interface RedactReport {
  characters: number;
  objects: number;
  annotations: number;
  imagesCovered: number;
  /** Form fields removed, with their values. */
  fields: number;
}

export const contentApi = {
  objects: (doc: DocId, page: number) => invoke<PageContent>("content_objects", { doc, page }),
  addText: (doc: DocId, page: number, at: Point, text: string, size: number, color: Color) =>
    invoke<Edited<Rect>>("add_text", { doc, page, at, text, size, color }),
  editText: (doc: DocId, page: number, index: number, text: string, replaceFont: boolean) =>
    invoke<Edited<null>>("edit_text", { doc, page, index, text, replaceFont }),
  move: (doc: DocId, page: number, index: number, rect: Rect) =>
    invoke<Edited<null>>("move_object", { doc, page, index, rect }),
  remove: (doc: DocId, page: number, index: number) => invoke<Edited<null>>("delete_object", { doc, page, index }),
  addImage: (doc: DocId, page: number, path: string, rect: Rect) =>
    invoke<Edited<Rect>>("add_image", { doc, page, path, rect }),
  whiteout: (doc: DocId, page: number, rect: Rect) => invoke<Edited<null>>("whiteout", { doc, page, rect }),
  redact: (doc: DocId, page: number, rect: Rect) => invoke<Edited<RedactReport>>("redact", { doc, page, rect }),
  redactAsImage: (doc: DocId, page: number, rects: Rect[]) =>
    invoke<Edited<RedactReport>>("redact_as_image", { doc, page, rects }),
  find: (doc: DocId, sought: Sought[]) => invoke<Findings>("find_for_redaction", { doc, sought }),
  redactAreas: (doc: DocId, areas: PageAreas[]) => invoke<Edited<RedactReport>>("redact_areas", { doc, areas }),
  paragraphAt: (doc: DocId, page: number, index: number) => invoke<Paragraph>("paragraph_at", { doc, page, index }),
  editParagraph: (doc: DocId, page: number, indices: number[], text: string, replaceFont: boolean) =>
    invoke<Edited<{ before: number; after: number }>>("edit_paragraph", { doc, page, indices, text, replaceFont }),
  addPageMarks: (doc: DocId, marks: PageMarks) => invoke<Edited<number>>("add_page_marks", { doc, marks }),
  removePageMarks: (doc: DocId) => invoke<Edited<number>>("remove_page_marks", { doc }),
  batesFiles: (inputs: string[], folder: string, marks: PageMarks) =>
    invoke<BatesDone[]>("bates_files", { inputs, folder, marks }),
  compress: (doc: DocId, options: { maxDpi: number; quality: number }) =>
    invoke<Edited<{ images: number; streams: number; before: number; after: number }>>("compress", { doc, options }),
  split: (doc: DocId, parts: [number[], string][]) => invoke<number>("split", { doc, parts }),
  hiddenData: (doc: DocId) => invoke<SanitizeReport>("hidden_data", { doc }),
  sanitize: (doc: DocId, what: Sanitize) => invoke<Edited<SanitizeReport>>("sanitize", { doc, what }),
};

/** A block of lines around a text run (see `paragraphAt`). */
export interface Paragraph {
  indices: number[];
  /** Lines joined by spaces; a short line ends with a line break. */
  text: string;
  rect: Rect;
  lines: number;
  size: number;
}

export interface Band {
  left: string;
  center: string;
  right: string;
}

/** Headers, footers and a watermark; `{page}` and `{pages}` are filled in. */
export interface Bates {
  prefix: string;
  suffix: string;
  digits: number;
  start: number;
}

export interface BatesDone {
  output: string;
  first: string;
  last: string;
  pages: number;
}

export interface PageMarks {
  header: Band;
  footer: Band;
  size: number;
  color: Color;
  margin: number;
  firstNumber: number;
  /** What {bates} shows: prefix, a counter padded to `digits`, suffix. */
  bates?: Bates | null;
  watermark: { text: string; size: number; color: Color; opacity: number; angle: number; behind: boolean } | null;
  /** Zero-based; empty for all. */
  pages: number[];
}

/** Kinds of hidden data, chosen (`Sanitize`) or counted (`SanitizeReport`). */
export interface Sanitize {
  metadata: boolean;
  attachments: boolean;
  scripts: boolean;
  hiddenLayers: boolean;
}

export type SanitizeReport = { [K in keyof Sanitize]: number };

/** What to look for before redacting. */
export type Sought =
  | { kind: "text"; query: string; matchCase?: boolean; wholeWord?: boolean }
  | { kind: "emails" }
  | { kind: "phones" }
  | { kind: "cardNumbers" }
  | { kind: "ibans" };

export interface Finding {
  page: number;
  text: string;
  kind: "text" | "email" | "phone" | "card" | "iban";
  /** One per line. */
  rects: Rect[];
}

export interface Findings {
  findings: Finding[];
  pages: Record<string, PageGeometry>;
  truncated: boolean;
}

export interface PageAreas {
  page: number;
  rects: Rect[];
}

// ---- Password protection --------------------------------------------------------------

export type Protection =
  | { kind: "remove" }
  | {
      kind: "set";
      openPassword: string | null;
      permissionsPassword: string | null;
      allowPrint: boolean;
      allowCopy: boolean;
      allowChanges: boolean;
    };

export interface Security {
  encrypted: boolean;
  method: string | null;
  openPassword: boolean;
  allowed: { print: boolean; copy: boolean; changes: boolean };
  canChange: boolean;
  signed: boolean;
  pending: "set" | "remove" | null;
}

export const securityApi = {
  security: (doc: DocId) => invoke<Security>("security", { doc }),
  unlock: (doc: DocId, password: string) => invoke<Security>("unlock_permissions", { doc, password }),
  setProtection: (doc: DocId, protection: Protection) => invoke<DocState>("set_protection", { doc, protection }),
};

// ---- Cropping ---------------------------------------------------------------------------

export type Crop =
  | { kind: "margins"; left: number; bottom: number; right: number; top: number }
  | { kind: "trim"; padding: number }
  | { kind: "reset" };

export const cropApi = {
  crop: (doc: DocId, pages: number[], crop: Crop) => invoke<DocState>("crop_pages", { doc, pages, crop }),
  contentBox: (doc: DocId, page: number) => invoke<Rect | null>("content_box", { doc, page }),
  boxes: (doc: DocId, page: number) => invoke<{ geometry: PageGeometry; media: Rect }>("page_boxes", { doc, page }),
};

// ---- Pages from images ------------------------------------------------------------------

export interface ImageLayout {
  /** Portrait page size in points, or null for each image's own size. */
  page: { width: number; height: number } | null;
  autoRotate: boolean;
  fit: "fit" | "fill";
  margin: number;
}

export const IMAGE_EXTENSIONS = ["jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif"];

export const imagesApi = {
  toPdf: (paths: string[], layout: ImageLayout) => invoke<DocInfo>("images_to_pdf", { paths, layout }),
  insert: (doc: DocId, at: number, paths: string[], layout: ImageLayout) =>
    invoke<DocState>("insert_images", { doc, at, paths, layout }),
};

export const measureApi = {
  pageScales: (doc: DocId, page: number) => invoke<PageScale[]>("page_scales", { doc, page }),
};
