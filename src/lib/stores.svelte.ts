// App state: the open documents, one tab each. The active one is `doc`; the
// shared stores (viewer, editor, layers) hold its state, and a tab keeps the
// rest of it while another is active.

import { message, open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  api,
  editApi,
  errorMessage,
  isCoreError,
  recentApi,
  viewerApi,
  type DocInfo,
  type DocState,
  type OutlineItem,
  type RecentFile,
} from "./api";
import { editor } from "./editor.svelte";
import { t, tn } from "./i18n.svelte";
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

export interface Tab {
  doc: DocInfo;
  outline: OutlineItem[];
  /** Where it was left; applied when it becomes active again. */
  view: SavedView | null;
  /** Undo, redo and unsaved state, kept while inactive. */
  state: DocState | null;
}

/** Documents open at once. */
const MAX_TABS = 20;

class Session {
  doc = $state<DocInfo | null>(null);
  outline = $state<OutlineItem[]>([]);
  tabs = $state<Tab[]>([]);
  /** The document shown read-only beside the active one, if any. */
  beside = $state<number | null>(null);
  /** The pane beside follows the active document's page. */
  inStep = $state(true);

  get activeIndex(): number {
    return this.tabs.findIndex((t) => t.doc.id === this.doc?.id);
  }

  /** Unsaved changes in tab `t`. */
  tabDirty(t: Tab): boolean {
    return t.doc.id === this.doc?.id ? this.dirty : (t.state?.dirty ?? false);
  }

  /** Keeps the active document's state in its tab. */
  private stash() {
    const i = this.activeIndex;
    const doc = this.doc;
    if (i < 0 || !doc) return;
    const view = viewer.doc?.id === doc.id ? viewer.savedView() : this.tabs[i]!.view;
    this.tabs[i] = { doc, outline: this.outline, view, state: editor.docState };
    // Its pages may now render anywhere (beside, or not at all).
    void viewerApi.setWantedPages(doc.id, null).catch(() => {});
  }

  /** Makes `tab` the active document, or shows none. */
  private show(tab: Tab | null) {
    if (tab) {
      viewer.pendingView = tab.view;
      this.doc = tab.doc;
      this.outline = tab.outline;
      editor.reset(tab.state ?? stateOf(tab.doc), tab.doc.id);
    } else {
      this.doc = null;
      this.outline = [];
      editor.reset(null, -1);
    }
    if (this.beside === (tab?.doc.id ?? null) || !this.tabs.some((t) => t.doc.id === this.beside)) this.beside = null;
    forms.reset();
    pages.reset();
    content.reset();
    links.reset();
  }

  /** Switches to the tab of document `id`. */
  async activate(id: number) {
    if (this.doc?.id === id) return;
    const tab = this.tabs.find((t) => t.doc.id === id);
    if (!tab) return;
    await editor.settle();
    this.stash();
    this.show(this.tabs.find((t) => t.doc.id === id) ?? null);
  }

  /** The next (1) or previous (-1) tab, wrapping round. */
  async cycle(by: 1 | -1) {
    const n = this.tabs.length;
    if (n < 2) return;
    const i = (this.activeIndex + by + n) % n;
    await this.activate(this.tabs[i]!.doc.id);
  }

  /** Closes the tab of `id`, asking first if it has unsaved changes. */
  async closeTab(id: number): Promise<boolean> {
    await this.activate(id);
    return this.close();
  }

  /** Shows document `id` beside the active one; null hides the pane. */
  showBeside(id: number | null) {
    this.beside = id !== null && id !== this.doc?.id && this.tabs.some((t) => t.doc.id === id) ? id : null;
  }

  /** Swaps the active document and the one beside it. */
  async swapBeside() {
    const left = this.doc?.id;
    const right = this.beside;
    if (left === undefined || right === null) return;
    await this.activate(right);
    this.beside = left;
  }

  /** Asks about every tab with unsaved changes, showing each in turn. True
   * means go ahead and close them all. */
  async confirmCloseAll(): Promise<boolean> {
    for (const t of [...this.tabs]) {
      if (!this.tabDirty(t)) continue;
      await this.activate(t.doc.id);
      if (!(await this.confirmClose())) return false;
    }
    return true;
  }

  /** Closes every tab without asking. */
  async closeAll() {
    while (this.doc) await this.closeCurrent();
  }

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

  /** Shows a document the engine just opened in a new tab after this one. */
  private async addTab(doc: DocInfo, outline: OutlineItem[], view: Tab["view"]) {
    await editor.settle();
    this.stash();
    const tab: Tab = { doc, outline, view, state: stateOf(doc) };
    const at = this.activeIndex + 1;
    this.tabs = [...this.tabs.slice(0, at || this.tabs.length), tab, ...this.tabs.slice(at || this.tabs.length)];
    this.password = null;
    this.show(tab);
  }

  /** Shows a document made in memory (no file yet) in a new tab. */
  async openNew(doc: DocInfo) {
    if (this.tabs.length >= MAX_TABS) {
      await api.close(doc.id).catch(() => {});
      this.error = t("Close a tab first: {max} documents can be open at once.", { max: MAX_TABS });
      return;
    }
    await this.addTab(doc, [], null);
  }

  /** Opens `path` in a new tab, or switches to its tab if it is open. */
  async openPath(path: string, password?: string) {
    const open = this.tabs.find((t) => t.doc.path === path);
    if (open) {
      this.password = null;
      await this.activate(open.doc.id);
      return;
    }
    if (this.tabs.length >= MAX_TABS) {
      this.error = t("Close a tab first: {max} documents can be open at once.", { max: MAX_TABS });
      return;
    }
    this.busy = true;
    this.error = null;
    try {
      const doc = await api.open(path, password);
      const same = this.tabs.find((t) => doc.path !== null && t.doc.path === doc.path);
      if (same) {
        // The same file under another name (a link, or different case).
        await api.close(doc.id).catch(() => {});
        this.password = null;
        await this.activate(same.doc.id);
        return;
      }
      const outline = doc.hasOutline ? await api.outline(doc.id) : [];
      // Reopen at the page and zoom the file was left at.
      const view = await recentApi.view(doc.path ?? path).catch(() => null);
      void this.remember(doc.path ?? path, view ?? { page: 0, zoomMode: "auto", zoom: 1 });
      await this.addTab(doc, outline, view);
      if (doc.repaired !== null)
        editor.notice = tn(
          doc.repaired,
          "This file was damaged. Feuillet repaired it and could read {n} page: save it to keep the repaired copy.",
          "This file was damaged. Feuillet repaired it and could read {n} pages: save it to keep the repaired copy.",
        );
    } catch (err) {
      if (isCoreError(err) && (err.kind === "passwordRequired" || err.kind === "wrongPassword")) {
        this.password = { path, fileName: baseName(path), retry: err.kind === "wrongPassword" };
      } else {
        this.password = null;
        this.error = t("Couldn't open {name}: {reason}", { name: baseName(path), reason: errorMessage(err) });
      }
    } finally {
      this.busy = false;
    }
  }

  /** Closes the active document, asking first if it has unsaved changes.
   * Returns false when the user cancelled. */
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
    const name = this.doc.fileName ?? t("this document");
    // The dialog answers with the label of the button chosen.
    const save = t("Save");
    const dontSave = t("Don't Save");
    const choice = await message(t("Do you want to save the changes you made to {name}?", { name }), {
      title: t("Unsaved changes"),
      kind: "warning",
      buttons: { yes: save, no: dontSave, cancel: t("Cancel") },
    });
    if (choice === save || choice === "Yes") return this.save();
    return choice === dontSave || choice === "No";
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
      this.error = t("Couldn't save {name}: {reason}", { name: doc.fileName ?? t("the document"), reason: errorMessage(err) });
      return false;
    }
  }

  async saveAs(): Promise<boolean> {
    const doc = this.doc;
    if (!doc) return false;
    let path = await saveDialog({
      defaultPath: doc.path ?? doc.fileName ?? `${t("Untitled")}.pdf`,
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
      this.error = t("Couldn't save to {name}: {reason}", { name: baseName(path), reason: errorMessage(err) });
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
    const i = this.activeIndex;
    if (i >= 0) this.tabs[i] = { ...this.tabs[i]!, doc: info };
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

  /** Closes the active document without asking; the next tab, if any,
   * becomes active. */
  async closeCurrent() {
    const current = this.doc;
    if (!current) return;
    const i = this.activeIndex;
    const view = viewer.doc?.id === current.id ? viewer.savedView() : (this.tabs[i]?.view ?? null);
    if (current.path && view) await this.remember(current.path, view);
    this.tabs = this.tabs.filter((t) => t.doc.id !== current.id);
    this.show(this.tabs[Math.min(Math.max(i, 0), this.tabs.length - 1)] ?? null);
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
