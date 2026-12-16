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
