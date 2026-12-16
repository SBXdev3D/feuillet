// App state. One document per window for now.

import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, errorMessage, isCoreError, type DocInfo, type OutlineItem } from "./api";

export interface PasswordPrompt {
  path: string;
  fileName: string;
  /** True after a wrong attempt. */
  retry: boolean;
}

class Session {
  doc = $state<DocInfo | null>(null);
  outline = $state<OutlineItem[]>([]);
  busy = $state(false);
  error = $state<string | null>(null);
  password = $state<PasswordPrompt | null>(null);

  async chooseFile() {
    const picked = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: "PDF", extensions: ["pdf"] }],
    });
    if (typeof picked === "string") await this.openPath(picked);
  }

  async openPath(path: string, password?: string) {
    this.busy = true;
    this.error = null;
    try {
      const doc = await api.open(path, password);
      const outline = doc.hasOutline ? await api.outline(doc.id) : [];
      await this.closeCurrent();
      this.doc = doc;
      this.outline = outline;
      this.password = null;
      await setTitle(doc.fileName);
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

  async close() {
    await this.closeCurrent();
    await setTitle(null);
  }

  private async closeCurrent() {
    const current = this.doc;
    if (!current) return;
    this.doc = null;
    this.outline = [];
    try {
      await api.close(current.id);
    } catch (err) {
      console.warn("close failed", err);
    }
  }
}

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

async function setTitle(fileName: string | null) {
  try {
    await getCurrentWindow().setTitle(fileName ? `${fileName} — Feuillet` : "Feuillet");
  } catch {
    // Not running inside Tauri (plain browser preview).
  }
}

export const session = new Session();
