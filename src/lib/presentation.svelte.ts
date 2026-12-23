// Full screen and presentation mode. Presenting shows one page at a time,
// fitted to the screen on black, with the window covering the screen. That
// uses "simple" full screen (on macOS: no separate Space and no animation,
// the same as full screen elsewhere), left on exit; a window already in full
// screen stays so.

import { getCurrentWindow } from "@tauri-apps/api/window";
import { viewer } from "./viewer.svelte";
import { announcer } from "./a11y.svelte";
import { t } from "./i18n.svelte";

class Presentation {
  /** Presenting, and on which page. */
  active = $state(false);
  page = $state(0);
  /** Screen blacked out (B or . on a clicker). */
  blank = $state(false);
  /** The window is in (ordinary) full screen. */
  fullscreen = $state(false);
  private covering = false;

  async start() {
    try {
      this.fullscreen = await getCurrentWindow().isFullscreen();
      await getCurrentWindow().onResized(async () => {
        this.fullscreen = await getCurrentWindow().isFullscreen();
      });
    } catch {
      // Outside Tauri (tests): stays windowed.
    }
  }

  async toggleFullscreen() {
    await this.setFullscreen(!this.fullscreen);
  }

  private async setFullscreen(on: boolean) {
    try {
      await getCurrentWindow().setFullscreen(on);
      this.fullscreen = on;
    } catch (err) {
      console.error("full screen:", err);
    }
  }

  private async cover(on: boolean): Promise<boolean> {
    try {
      await getCurrentWindow().setSimpleFullscreen(on);
      return true;
    } catch (err) {
      console.error("presentation full screen:", err);
      return false;
    }
  }

  async present(from = viewer.currentPage) {
    if (!viewer.doc || this.active) return;
    this.page = Math.max(0, Math.min(from, viewer.doc.pageCount - 1));
    this.blank = false;
    this.active = true;
    announcer.say(t("Presenting. Arrow keys or space to move, Escape to stop."));
    if (!this.fullscreen) this.covering = await this.cover(true);
  }

  async stop() {
    if (!this.active) return;
    this.active = false;
    this.blank = false;
    viewer.goToPage(this.page);
    if (this.covering) await this.cover(false);
    this.covering = false;
  }

  go(page: number) {
    const count = viewer.doc?.pageCount ?? 0;
    const next = Math.max(0, Math.min(page, count - 1));
    this.blank = false;
    if (next !== this.page) {
      this.page = next;
      announcer.say(t("Page {n} of {count}", { n: next + 1, count }));
    }
  }

  next() {
    if (this.blank) this.blank = false;
    else this.go(this.page + 1);
  }

  previous() {
    if (this.blank) this.blank = false;
    else this.go(this.page - 1);
  }

  /** Keys while presenting; true when handled. Clickers send Page Up and
   * Page Down (some send arrows, and B or . to black out). */
  key(event: KeyboardEvent): boolean {
    if (event.metaKey || event.ctrlKey || event.altKey) return false;
    switch (event.key) {
      case "ArrowRight":
      case "ArrowDown":
      case "PageDown":
      case "Enter":
      case "n":
        this.next();
        return true;
      case " ":
        if (event.shiftKey) this.previous();
        else this.next();
        return true;
      case "ArrowLeft":
      case "ArrowUp":
      case "PageUp":
      case "Backspace":
      case "p":
        this.previous();
        return true;
      case "Home":
        this.go(0);
        return true;
      case "End":
        this.go((viewer.doc?.pageCount ?? 1) - 1);
        return true;
      case "b":
      case "B":
      case ".":
        this.blank = !this.blank;
        return true;
      case "Escape":
        void this.stop();
        return true;
    }
    return false;
  }
}

export const presentation = new Presentation();
