// Read aloud: the page or the selection spoken with the system's voices
// (the web view's speech synthesis), the word being read highlighted, and
// reading moved to any word that is clicked while the bar is open.
//
// Text goes to the voice a few sentences at a time. Each utterance keeps the
// start of every word in its text, so the voice's word boundaries map back to
// the word's box on the page.

import { viewerApi, type ViewRect, type WordBox } from "./api";
import { viewer } from "./viewer.svelte";
import { announcer } from "./a11y.svelte";
import { i18n, t } from "./i18n.svelte";

export interface Spot {
  page: number;
  word: number;
}

const VOICE_KEY = "feuillet.voice";
const RATE_KEY = "feuillet.speechRate";
export const RATES = [0.75, 1, 1.25, 1.5, 2];

/** Words per utterance: a chunk ends at the first sentence end after MIN
 * words, and at MAX words in any case. */
const MIN = 25;
const MAX = 90;

class Speech {
  /** The bar is open. */
  active = $state(false);
  /** Speaking now (false while paused or between pages). */
  speaking = $state(false);
  paused = $state(false);
  /** The word being read. */
  spot = $state<Spot | null>(null);
  rect = $state<ViewRect | null>(null);
  voices = $state<SpeechSynthesisVoice[]>([]);
  voiceURI = $state(localStorage.getItem(VOICE_KEY) ?? "");
  rate = $state(Number(localStorage.getItem(RATE_KEY)) || 1);
  /** Message shown in the bar (no voices, nothing to read). */
  notice = $state("");

  private words = new Map<number, WordBox[]>();
  private wordsDoc: number | null = null;
  private until: Spot | null = null;
  /** Changes on every start and stop, so events from cancelled utterances
   * are ignored. */
  private run = 0;
  /** The next word shown is where reading was started: bring it into view. */
  private jump = false;

  get available(): boolean {
    return typeof speechSynthesis !== "undefined";
  }

  start() {
    if (!this.available) return;
    const load = () => {
      this.voices = speechSynthesis.getVoices();
    };
    load();
    speechSynthesis.addEventListener("voiceschanged", load);
  }

  /** Voices, those for the document's language first, then those for the
   * interface's. */
  sortedVoices(): SpeechSynthesisVoice[] {
    const doc = documentLanguage();
    const ui = i18n.locale.split("-")[0]!.toLowerCase();
    const rank = (v: SpeechSynthesisVoice) => {
      const base = baseOf(v.lang);
      return doc && base === doc ? 0 : base === ui ? 1 : 2;
    };
    return [...this.voices].sort((a, b) => rank(a) - rank(b) || a.lang.localeCompare(b.lang) || a.name.localeCompare(b.name));
  }

  /** The voice chosen in the bar; with none chosen, one for the language the
   * document declares, if the system has one (else the system's voice). */
  private voice(): SpeechSynthesisVoice | undefined {
    if (this.voiceURI) {
      const chosen = this.voices.find((v) => v.voiceURI === this.voiceURI);
      if (chosen) return chosen;
    }
    const tag = viewer.doc?.language?.toLowerCase();
    if (!tag) return undefined;
    const base = baseOf(tag);
    const exact = this.voices.filter((v) => v.lang.toLowerCase().replace("_", "-") === tag);
    const near = this.voices.filter((v) => baseOf(v.lang) === base);
    const pick = (list: SpeechSynthesisVoice[]) => list.find((v) => v.default) ?? list.find((v) => v.localService) ?? list[0];
    return pick(exact) ?? pick(near);
  }

  setVoice(uri: string) {
    this.voiceURI = uri;
    if (uri) localStorage.setItem(VOICE_KEY, uri);
    else localStorage.removeItem(VOICE_KEY);
    this.restart();
  }

  setRate(rate: number) {
    this.rate = rate;
    if (rate === 1) localStorage.removeItem(RATE_KEY);
    else localStorage.setItem(RATE_KEY, String(rate));
    this.restart();
  }

  /** Reads the selection if there is one, otherwise from the top of the
   * current page (or from where the bar last stopped). */
  async readSelectionOrPage() {
    if (!viewer.doc) return;
    const picked = await this.selected();
    if (picked) return this.read(picked.from, picked.to);
    const page = viewer.currentPage;
    const words = await this.pageWords(page);
    // The first word showing at the top of the window.
    const top = (viewer.viewport.top - viewer.layout.tops[page]!) / viewer.layout.scale;
    const first = Math.max(
      0,
      words.findIndex((w) => w.rect.y + w.rect.height > top),
    );
    return this.read({ page, word: first });
  }

  /** Starts reading at `from`, stopping after `to` (inclusive) if given. */
  async read(from: Spot, to: Spot | null = null) {
    if (!this.available || !viewer.doc) return;
    this.active = true;
    this.notice = "";
    if (this.voices.length === 0) this.voices = speechSynthesis.getVoices();
    this.until = to;
    this.jump = true;
    const run = ++this.run;
    speechSynthesis.cancel();
    this.paused = false;
    await this.speakFrom(from, run);
  }

  /** Moves reading to the word at (x, y), in view points on `page`. */
  async readAt(page: number, x: number, y: number) {
    const words = await this.pageWords(page);
    const i = wordAt(words, x, y);
    if (i >= 0) await this.read({ page, word: i });
  }

  pause() {
    if (!this.speaking || this.paused) return;
    speechSynthesis.pause();
    this.paused = true;
  }

  resume() {
    if (!this.paused) return;
    this.paused = false;
    if (speechSynthesis.paused) speechSynthesis.resume();
    else if (this.spot) void this.read(this.spot, this.until);
  }

  toggle() {
    if (this.paused) this.resume();
    else if (this.speaking) this.pause();
    else if (this.spot) void this.read(this.spot, this.until);
    else void this.readSelectionOrPage();
  }

  /** Stops and closes the bar. */
  stop() {
    this.run++;
    if (this.available) speechSynthesis.cancel();
    this.active = false;
    this.speaking = false;
    this.paused = false;
    this.spot = null;
    this.rect = null;
    this.notice = "";
    this.words.clear();
  }

  /** Forgets cached words (the document changed). */
  invalidate(page?: number) {
    if (page === undefined) this.words.clear();
    else this.words.delete(page);
  }

  private restart() {
    if (this.speaking && !this.paused && this.spot) void this.read(this.spot, this.until);
  }

  async pageWords(page: number): Promise<WordBox[]> {
    const doc = viewer.doc;
    if (!doc) return [];
    if (this.wordsDoc !== doc.id) {
      this.words.clear();
      this.wordsDoc = doc.id;
    }
    const cached = this.words.get(page);
    if (cached) return cached;
    const words = await viewerApi.pageWords(doc.id, page);
    if (viewer.doc?.id === doc.id) this.words.set(page, words);
    return words;
  }

  private async speakFrom(from: Spot, run: number) {
    const doc = viewer.doc;
    if (!doc) return;
    let { page, word } = from;
    // Skip pages without text (scans before OCR, blank pages).
    let words = await this.pageWords(page);
    while (word >= words.length) {
      page += 1;
      word = 0;
      if (page >= doc.pageCount || (this.until && page > this.until.page)) return this.finished(run);
      words = await this.pageWords(page);
      if (run !== this.run) return;
    }
    if (run !== this.run) return;

    const last = this.until && this.until.page === page ? Math.min(this.until.word, words.length - 1) : words.length - 1;
    let end = word;
    while (end < last && end - word + 1 < MAX && !(end - word + 1 >= MIN && /[.!?…:;]["»”’)]?$/.test(words[end]!.text))) end++;

    const starts: number[] = [];
    let text = "";
    for (let i = word; i <= end; i++) {
      if (i > word) text += " ";
      starts.push(text.length);
      text += words[i]!.text;
    }

    const u = new SpeechSynthesisUtterance(text);
    const voice = this.voice();
    if (voice) {
      u.voice = voice;
      u.lang = voice.lang;
    }
    u.rate = this.rate;
    u.volume = this.volume;
    const show = (i: number) => {
      if (run !== this.run) return;
      // Follow the reading while the last word is still in view; once the
      // reader scrolls elsewhere, leave the view alone.
      const before = this.spot && this.rect ? this.inView(this.spot.page, this.rect) : true;
      const jump = this.jump;
      this.jump = false;
      this.spot = { page, word: i };
      this.rect = words[i]!.rect;
      if ((before || jump) && !this.inView(page, words[i]!.rect)) viewer.goToPage(page, words[i]!.rect.y, words[i]!.rect.x);
    };
    u.onstart = () => {
      if (run !== this.run) return;
      this.speaking = true;
      show(word);
    };
    u.onboundary = (e) => {
      if (e.name && e.name !== "word") return;
      show(word + upperBound(starts, e.charIndex) - 1);
    };
    u.onend = () => {
      if (run !== this.run) return;
      if (this.until && page === this.until.page && end >= this.until.word) return this.finished(run);
      void this.speakFrom({ page, word: end + 1 }, run);
    };
    u.onerror = (e) => {
      if (run !== this.run || e.error === "canceled" || e.error === "interrupted") return;
      this.speaking = false;
      this.notice = t("Reading aloud stopped: {error}", { error: e.error });
    };
    speechSynthesis.speak(u);
  }

  /** Volume of the voice; scripted runs turn it down to 0. */
  volume = 1;

  private finished(run: number) {
    if (run !== this.run) return;
    this.speaking = false;
    this.paused = false;
    this.spot = null;
    this.rect = null;
    announcer.say(t("Finished reading"));
  }

  /** Whether a word's box is inside the window. */
  private inView(page: number, r: ViewRect): boolean {
    const el = viewer.scroller;
    const l = viewer.layout;
    if (!el || l.tops[page] === undefined) return true;
    const top = l.tops[page]! + r.y * l.scale;
    const bottom = top + r.height * l.scale;
    return top >= el.scrollTop + 8 && bottom <= el.scrollTop + el.clientHeight - 8;
  }

  /** The words under the text selection: the first and last selected word. */
  private async selected(): Promise<{ from: Spot; to: Spot } | null> {
    const sel = window.getSelection();
    if (!sel || sel.isCollapsed || sel.rangeCount === 0) return null;
    const rects = [...sel.getRangeAt(0).getClientRects()].filter((r) => r.width > 0 && r.height > 0);
    if (rects.length === 0) return null;
    let from: Spot | null = null;
    let to: Spot | null = null;
    const pagesEl = [...document.querySelectorAll<HTMLElement>(".page[data-page]")];
    for (const el of pagesEl) {
      const box = el.getBoundingClientRect();
      const mine = rects.filter((r) => r.bottom > box.top && r.top < box.bottom && r.right > box.left && r.left < box.right);
      if (mine.length === 0) continue;
      const page = Number(el.dataset.page) - 1;
      const words = await this.pageWords(page);
      const scale = viewer.layout.scale;
      words.forEach((w, i) => {
        const cx = box.left + (w.rect.x + w.rect.width / 2) * scale;
        const cy = box.top + (w.rect.y + w.rect.height / 2) * scale;
        if (mine.some((r) => cx >= r.left - 1 && cx <= r.right + 1 && cy >= r.top - 1 && cy <= r.bottom + 1)) {
          if (!from || page < from.page || (page === from.page && i < from.word)) from = { page, word: i };
          if (!to || page > to.page || (page === to.page && i > to.word)) to = { page, word: i };
        }
      });
    }
    return from && to ? { from, to } : null;
  }
}

/** Index of the first start greater than `x`. */
function upperBound(starts: number[], x: number): number {
  let lo = 0;
  let hi = starts.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (starts[mid]! <= x) lo = mid + 1;
    else hi = mid;
  }
  return Math.max(1, lo);
}

/** The word under (x, y), or the nearest word on that line, or -1. */
export function wordAt(words: WordBox[], x: number, y: number): number {
  let best = -1;
  let bestGap = Infinity;
  words.forEach((w, i) => {
    const r = w.rect;
    if (y < r.y - 2 || y > r.y + r.height + 2) return;
    const gap = x < r.x ? r.x - x : x > r.x + r.width ? x - (r.x + r.width) : 0;
    if (gap < bestGap) {
      best = i;
      bestGap = gap;
    }
  });
  return bestGap <= 40 ? best : -1;
}

export const speech = new Speech();

/** "pt-BR" → "pt". */
const baseOf = (lang: string) => lang.toLowerCase().split(/[-_]/)[0]!;

/** The base language the open document declares, if any. */
function documentLanguage(): string | null {
  const tag = viewer.doc?.language;
  return tag ? baseOf(tag) : null;
}
