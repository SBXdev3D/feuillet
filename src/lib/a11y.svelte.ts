// Accessibility helpers: spoken announcements, descriptions of what is on a
// page, arrow keys in radio groups, nudging with the keyboard, and the
// high-contrast setting.
import type { Annotation, Color, ContentObject } from "./api";
import { t } from "./i18n.svelte";

// ---- Announcements ---------------------------------------------------------------

class Announcer {
  /** Read out by screen readers through a live region in the app. */
  message = $state("");
  private seq = 0;

  say(message: string) {
    // The same words again must still be read: clear, then set.
    const n = ++this.seq;
    this.message = "";
    queueMicrotask(() => {
      if (n === this.seq) this.message = message;
    });
  }
}

export const announcer = new Announcer();

// ---- Descriptions --------------------------------------------------------------------

const KIND_NAMES: Record<string, string> = {
  highlight: "Highlight",
  underline: "Underline",
  strikeOut: "Strikethrough",
  squiggly: "Squiggly underline",
  note: "Note",
  textBox: "Text box",
  ink: "Drawing",
  shape: "Shape",
  square: "Rectangle",
  circle: "Ellipse",
  arrow: "Arrow",
  line: "Line",
  stamp: "Stamp",
  signature: "Signature",
  measure: "Measurement",
};

const COLOR_NAMES: Record<string, string> = {
  "#ffd400": "Yellow",
  "#ff8a3d": "Orange",
  "#e5484d": "Red",
  "#30a46c": "Green",
  "#3e63dd": "Blue",
  "#8e4ec6": "Purple",
  "#1c1c1c": "Black",
};

/** A colour's name for people, for the colours Feuillet offers. */
export function colorName(c: Color): string {
  const name = COLOR_NAMES[c.toLowerCase()];
  return name ? t(name) : c;
}

function clip(s: string, n = 80): string {
  const t = s.replace(/\s+/g, " ").trim();
  return t.length > n ? `${t.slice(0, n - 1)}…` : t;
}

/** What an annotation is, who made it and what it says, in a sentence. */
export function describeAnnotation(a: Annotation): string {
  const kind = t(KIND_NAMES[a.kind] ?? a.subtype ?? "Annotation");
  const head = a.author ? t("{kind} by {author}", { kind, author: a.author }) : kind;
  return a.contents?.trim() ? t("{label}: {text}", { label: head, text: clip(a.contents) }) : head;
}

/** A page object, in a few words. */
export function describeObject(o: ContentObject): string {
  if (o.kind === "image") return o.pixels ? t("Image, {w} by {h} pixels", { w: o.pixels[0], h: o.pixels[1] }) : t("Image");
  const size = o.size ? `, ${t("{size} point", { size: Math.round(o.size * 10) / 10 })}` : "";
  return `${t("Text: {text}", { text: clip(o.text ?? "") })}${o.font ? `, ${o.font}` : ""}${size}`;
}

// ---- Radio groups --------------------------------------------------------------------

/** Arrow keys move between, and choose, the radios of a group; only the
 * chosen one is in the tab order. */
export function radiogroup(node: HTMLElement) {
  const radios = () => [...node.querySelectorAll<HTMLElement>('[role="radio"]')];
  const sync = () => {
    const all = radios();
    const on = all.findIndex((r) => r.getAttribute("aria-checked") === "true");
    all.forEach((r, i) => (r.tabIndex = i === (on < 0 ? 0 : on) ? 0 : -1));
  };
  const onKey = (e: KeyboardEvent) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!step) return;
    const all = radios();
    const at = all.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    e.preventDefault();
    e.stopPropagation();
    const next = all[(at + step + all.length) % all.length]!;
    next.focus();
    next.click();
  };
  const observer = new MutationObserver(sync);
  observer.observe(node, { subtree: true, attributes: true, attributeFilter: ["aria-checked"], childList: true });
  sync();
  node.addEventListener("keydown", onKey);
  return {
    destroy() {
      observer.disconnect();
      node.removeEventListener("keydown", onKey);
    },
  };
}

// ---- Nudging ---------------------------------------------------------------------------

/** The offset, in points, an arrow key asks for: 1 point, 10 with Shift. */
export function arrowStep(e: KeyboardEvent): { dx: number; dy: number } | null {
  const n = e.shiftKey ? 10 : 1;
  switch (e.key) {
    case "ArrowLeft":
      return { dx: -n, dy: 0 };
    case "ArrowRight":
      return { dx: n, dy: 0 };
    case "ArrowUp":
      return { dx: 0, dy: -n };
    case "ArrowDown":
      return { dx: 0, dy: n };
    default:
      return null;
  }
}

/** Collects arrow presses into one move, made once the keys rest, so a
 * held key is one undo step. Offsets are in view points. */
export class Nudge {
  key = $state<number | null>(null);
  dx = $state(0);
  dy = $state(0);
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(private commit: (key: number, dx: number, dy: number) => void) {}

  add(key: number, dx: number, dy: number) {
    if (this.key !== key) this.flush();
    this.key = key;
    this.dx += dx;
    this.dy += dy;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.flush(), 450);
  }

  flush() {
    clearTimeout(this.timer);
    const { key, dx, dy } = this;
    this.key = null;
    this.dx = this.dy = 0;
    if (key !== null && (dx || dy)) this.commit(key, dx, dy);
  }
}

// ---- High contrast ---------------------------------------------------------------------

export type ContrastMode = "auto" | "on" | "off";
const CONTRAST_KEY = "feuillet.contrast";

class Contrast {
  mode = $state<ContrastMode>("auto");
  private system = $state(false);

  /** Whether high contrast is in effect. */
  get on(): boolean {
    return this.mode === "on" || (this.mode === "auto" && this.system);
  }

  start() {
    const saved = localStorage.getItem(CONTRAST_KEY);
    if (saved === "on" || saved === "off") this.mode = saved;
    const query = window.matchMedia("(prefers-contrast: more)");
    this.system = query.matches;
    query.addEventListener("change", (e) => {
      this.system = e.matches;
      this.apply();
    });
    this.apply();
  }

  set(mode: ContrastMode) {
    this.mode = mode;
    if (mode === "auto") localStorage.removeItem(CONTRAST_KEY);
    else localStorage.setItem(CONTRAST_KEY, mode);
    this.apply();
  }

  /** On when off and the other way round; back to the system's when that matches. */
  toggle() {
    const want = !this.on;
    this.set(want === this.system ? "auto" : want ? "on" : "off");
    announcer.say(this.on ? t("High contrast on") : t("High contrast off"));
  }

  private apply() {
    document.documentElement.classList.toggle("high-contrast", this.on);
  }
}

export const contrast = new Contrast();
