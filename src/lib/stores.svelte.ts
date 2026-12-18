// App state. One document per window for now.

import { message, open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  api,
  editApi,
  errorMessage,
  isCoreError,
  recentApi,
  type DocInfo,
  type OutlineItem,
  type RecentFile,
} from "./api";
import { editor } from "./editor.svelte";
import { forms, pages } from "./pages.svelte";
import { content } from "./content.svelte";
import { links } from "./links.svelte";
import { viewer, type SavedView } from "./viewer.svelte";

export interface PasswordPrompt {
  path: string;
  fileName: string;
  /** True after a wrong attempt. */
  retry: boolean;
}

class Session {
  doc = $state<DocInfo | null>(null);
  outline = $state<OutlineItem[]>([]);

  /** Reads the outline again, after an edit, undo or redo. */
  async reloadOutline() {
    const doc = this.doc;
    if (!doc) return;
    const outline = await api.outline(doc.id).catch(() => null);
    if (outline && this.doc === doc) this.outline = outline;
  }
  busy = $state(false);
  error = $state<string | null>(null);
  password = $state<PasswordPrompt | null>(null);
  /** Recently opened files that still exist, most recent first. */
  recent = $state<RecentFile[]>([]);

  /** Unsaved changes in the open document. */
  get dirty(): boolean {
    return editor.docState?.dirty ?? false;
  }

  async chooseFile() {
    const picked = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: "PDF", extensions: ["pdf"] }],
    });
    if (typeof picked === "string") await this.openPath(picked);
  }

  /** Opens `path`, replacing the current document. Asks first when the current
   * document has unsaved changes (not again on a password retry). */
  async openPath(path: string, password?: string) {
    if (password === undefined && !(await this.confirmClose())) return;
    this.busy = true;
    this.error = null;
    try {
      const doc = await api.open(path, password);
      const outline = doc.hasOutline ? await api.outline(doc.id) : [];
      await this.closeCurrent();
      // Reopen at the page and zoom the file was left at.
      const view = await recentApi.view(doc.path ?? path).catch(() => null);
      viewer.pendingView = view;
      void this.remember(doc.path ?? path, view ?? { page: 0, zoomMode: "auto", zoom: 1 });
      this.doc = doc;
      this.outline = outline;
      this.password = null;
      editor.reset(stateOf(doc), doc.id);
      forms.reset();
      pages.reset();
      content.reset();
      links.reset();
    } catch (err) {
      if (isCoreError(err) && (err.kind === "passwordRequired" || err.kind === "wrongPassword")) {
        this.password = { path, fileName: baseName(path), retry: err.kind === "wrongPassword" };
      } else {
        this.password = null;
        this.error = `Couldn't open ${baseName(path)}: ${errorMessage(err)}`;
      }
    } finally {
      this.busy = false;
    }
  }

  /** Closes the document, asking first if it has unsaved changes. Returns
   * false when the user cancelled. */
  async close(): Promise<boolean> {
    if (!(await this.confirmClose())) return false;
    await this.closeCurrent();
    return true;
  }

  /** If there are unsaved changes, asks whether to save them. True means go
   * ahead: nothing to save, saved, or the user chose not to save. */
  async confirmClose(): Promise<boolean> {
    if (!this.doc || !this.dirty) return true;
    await editor.settle();
    if (!this.dirty) return true;
    const name = this.doc.fileName ?? "this document";
    const choice = await message(`Do you want to save the changes you made to ${name}?`, {
      title: "Unsaved changes",
      kind: "warning",
      buttons: { yes: "Save", no: "Don't Save", cancel: "Cancel" },
    });
    if (choice === "Save" || choice === "Yes") return this.save();
    return choice === "Don't Save" || choice === "No";
  }

  /** Saves over the file, or asks where to save if there is none. */
  async save(): Promise<boolean> {
    const doc = this.doc;
    if (!doc) return false;
    if (!doc.path) return this.saveAs();
    await editor.settle();
    try {
      await editor.apply(await editApi.save(doc.id));
      return true;
    } catch (err) {
      this.error = `Couldn't save ${doc.fileName ?? "the document"}: ${errorMessage(err)}`;
      return false;
    }
  }

  async saveAs(): Promise<boolean> {
    const doc = this.doc;
    if (!doc) return false;
    let path = await saveDialog({
      defaultPath: doc.path ?? doc.fileName ?? "Untitled.pdf",
      filters: [{ name: "PDF", extensions: ["pdf"] }],
    });
    if (!path) return false;
    if (!/\.pdf$/i.test(path)) path += ".pdf";
    await editor.settle();
    try {
      const info = await editApi.saveAs(doc.id, path);
      this.updateInfo(info);
      return true;
    } catch (err) {
      this.error = `Couldn't save to ${baseName(path)}: ${errorMessage(err)}`;
      return false;
    }
  }

  /** Fetches the document's info again after an edit that changed pages. */
  async refreshInfo() {
    const doc = this.doc;
    if (!doc) return;
    try {
      this.updateInfo(await api.info(doc.id));
    } catch (err) {
      console.warn("info failed", err);
    }
  }

  private updateInfo(info: DocInfo) {
    if (info.id !== this.doc?.id) return;
    this.doc = info;
    viewer.replaceDoc(info);
    editor.docState = stateOf(info);
  }

  async loadRecent() {
    try {
      this.recent = await recentApi.list();
    } catch (err) {
      console.warn("recent files failed", err);
    }
  }

  /** Forgets one recent file, or all of them. */
  async forgetRecent(path?: string) {
    await recentApi.forget(path).catch(() => {});
    await this.loadRecent();
  }

  private async remember(path: string, view: SavedView) {
    try {
      await recentApi.remember({ path, ...view, openedAt: 0 });
    } catch (err) {
      console.warn("remember failed", err);
    }
    await this.loadRecent();
  }

  /** Closes without asking. */
  async closeCurrent() {
    const current = this.doc;
    if (!current) return;
    if (current.path && viewer.doc?.id === current.id) {
      await this.remember(current.path, viewer.savedView());
    }
    this.doc = null;
    this.outline = [];
    editor.reset(null, -1);
    forms.reset();
    pages.reset();
    content.reset();
    links.reset();
    try {
      await api.close(current.id);
    } catch (err) {
      console.warn("close failed", err);
    }
  }
}

function stateOf(doc: DocInfo) {
  return { rev: doc.rev, changed: [], dirty: doc.dirty, canUndo: doc.canUndo, canRedo: doc.canRedo };
}

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** "• name.pdf — Feuillet" while there are unsaved changes. */
export async function setTitle(fileName: string | null, dirty: boolean) {
  try {
    const name = fileName ? `${dirty ? "• " : ""}${fileName} — Feuillet` : "Feuillet";
    await getCurrentWindow().setTitle(name);
  } catch {
    // Not running inside Tauri (plain browser preview).
  }
}

export const session = new Session();
