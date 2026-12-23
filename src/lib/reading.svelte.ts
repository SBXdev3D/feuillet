// Reading colours for pages: normal, dark or sepia. Separate from the app's
// light or dark theme; images inside pages keep their own colours.

import { t } from "./i18n.svelte";
import { announcer } from "./a11y.svelte";

export type PageColors = "normal" | "dark" | "sepia";

const KEY = "feuillet.pageColors";

/** Page background while the image loads, matching the engine's scheme. */
const BACKGROUND: Record<PageColors, string> = { normal: "#fff", dark: "#1e1e1e", sepia: "#f4ecd8" };

class Reading {
  colors = $state<PageColors>("normal");

  start() {
    const saved = localStorage.getItem(KEY);
    if (saved === "dark" || saved === "sepia") this.colors = saved;
    this.apply();
  }

  set(colors: PageColors) {
    this.colors = colors;
    if (colors === "normal") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, colors);
    this.apply();
    announcer.say(colors === "dark" ? t("Dark pages") : colors === "sepia" ? t("Sepia pages") : t("Normal pages"));
  }

  private apply() {
    document.documentElement.style.setProperty("--page-bg", BACKGROUND[this.colors]);
  }
}

export const reading = new Reading();
