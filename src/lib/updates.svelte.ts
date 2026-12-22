// Updates through the Tauri updater: GitHub releases carry latest.json and
// the app archive signed with Feuillet's update key (see
// scripts/release-mac.sh). Installed builds check once a day at launch;
// "Check for Updates…" in the palette checks at any time.
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { errorMessage } from "./api";
import { t } from "./i18n.svelte";
import { session } from "./stores.svelte";

const LAST_CHECK = "feuillet.updateCheck";
const DAY = 24 * 60 * 60 * 1000;

class Updates {
  /** A newer version, offered until installed or put off. */
  available = $state<Update | null>(null);
  state = $state<"idle" | "checking" | "downloading" | "installed">("idle");
  /** Download progress from 0 to 1, or null when the size is unknown. */
  progress = $state<number | null>(null);
  /** The result of a check asked for, or why an update failed. */
  message = $state<string | null>(null);

  /** At launch: in installed builds, at most once a day, after a pause so
   * it never slows opening a file. */
  start() {
    if (import.meta.env.DEV) return;
    const last = Number(localStorage.getItem(LAST_CHECK) ?? 0);
    if (Date.now() - last < DAY) return;
    setTimeout(() => void this.check(true), 8000);
  }

  /** Asks GitHub for a newer version. `quiet` says nothing unless there is
   * one. */
  async check(quiet = false) {
    if (this.state !== "idle") return;
    this.state = "checking";
    this.message = null;
    try {
      const update = await check();
      localStorage.setItem(LAST_CHECK, String(Date.now()));
      this.available = update;
      if (!update && !quiet) this.message = t("Feuillet is up to date.");
    } catch (err) {
      if (!quiet) this.message = t("Couldn't check for updates: {reason}", { reason: errorMessage(err) });
    } finally {
      this.state = "idle";
    }
  }

  /** Downloads and installs the update (its signature is checked first),
   * then restarts, asking about unsaved changes as quitting does. */
  async install() {
    const update = this.available;
    if (!update || this.state !== "idle") return;
    this.state = "downloading";
    this.progress = null;
    let total = 0;
    let received = 0;
    try {
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") total = event.data.contentLength ?? 0;
        else if (event.event === "Progress") {
          received += event.data.chunkLength;
          this.progress = total ? Math.min(1, received / total) : null;
        }
      });
      this.available = null;
      this.state = "installed";
      await this.restart();
    } catch (err) {
      this.state = "idle";
      this.message = t("The update couldn't be installed: {reason}", { reason: errorMessage(err) });
    }
  }

  /** Restarts into the installed version, unless the user keeps unsaved
   * changes open. */
  async restart() {
    if (!(await session.confirmCloseAll())) return;
    await session.closeAll();
    await relaunch();
  }

  /** Puts the offer off until the next check. */
  later() {
    this.available = null;
  }
}

export const updates = new Updates();
