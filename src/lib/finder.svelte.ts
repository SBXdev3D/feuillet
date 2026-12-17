// Find and Redact: look for words and kinds of personal data, review what
// was found on the pages, then redact the chosen ones as one undo step.

import { type Findings, type Sought, contentApi, errorMessage } from "./api";
import { content } from "./content.svelte";
import { editor } from "./editor.svelte";
import { session } from "./stores.svelte";
import { viewer } from "./viewer.svelte";

export const KINDS = [
  { id: "emails", label: "Email addresses" },
  { id: "phones", label: "Phone numbers" },
  { id: "cardNumbers", label: "Card numbers" },
  { id: "ibans", label: "IBANs" },
] as const;

export type KindId = (typeof KINDS)[number]["id"];

export const KIND_NAMES: Record<string, string> = {
  text: "Text",
  email: "Email",
  phone: "Phone",
  card: "Card",
  iban: "IBAN",
};

class Finder {
  open = $state(false);
  query = $state("");
  matchCase = $state(false);
  wholeWord = $state(false);
  kinds = $state<Record<KindId, boolean>>({ emails: false, phones: false, cardNumbers: false, ibans: false });
  results = $state<Findings | null>(null);
  /** Which findings will be redacted. */
  on = $state<boolean[]>([]);
  current = $state(-1);
  busy = $state(false);
  error = $state<string | null>(null);
  /** The editor version the results were found at. */
  private version = -1;

  get chosen(): number {
    return this.on.filter(Boolean).length;
  }

  /** Whether there is anything to look for. */
  get ready(): boolean {
    return !!this.query.trim() || Object.values(this.kinds).some(Boolean);
  }

  show() {
    this.open = true;
  }

  close() {
    this.open = false;
    this.clear();
  }

  clear() {
    this.results = null;
    this.on = [];
    this.current = -1;
    this.error = null;
    viewer.redactMarks = null;
  }

  /** Results go stale once the document changes. */
  checkVersion() {
    if (this.results && editor.version !== this.version) this.clear();
  }

  async run() {
    const doc = session.doc;
    if (!doc || !this.ready) return;
    const sought: Sought[] = [];
    if (this.query.trim()) {
      sought.push({ kind: "text", query: this.query, matchCase: this.matchCase, wholeWord: this.wholeWord });
    }
    for (const k of KINDS) if (this.kinds[k.id]) sought.push({ kind: k.id });
    this.busy = true;
    this.error = null;
    try {
      await editor.settle();
      const results = await contentApi.find(doc.id, sought);
      this.version = editor.version;
      this.results = results;
      this.on = results.findings.map(() => true);
      this.current = -1;
      this.syncMarks();
      if (results.findings[0]) this.focus(0);
    } catch (err) {
      this.error = errorMessage(err);
    } finally {
      this.busy = false;
    }
  }

  toggle(i: number) {
    this.on[i] = !this.on[i];
    this.syncMarks();
  }

  setAll(value: boolean) {
    this.on = this.on.map(() => value);
    this.syncMarks();
  }

  /** Shows finding `i` on its page. */
  focus(i: number) {
    const f = this.results?.findings[i];
    const geometry = f && this.results?.pages[String(f.page)];
    if (!f || !geometry || !f.rects[0]) return;
    this.current = i;
    this.syncMarks();
    viewer.reveal(f.page, geometry, f.rects[0]);
  }

  private syncMarks() {
    const r = this.results;
    viewer.redactMarks = r
      ? {
          items: r.findings.map((f, i) => ({ page: f.page, rects: f.rects, on: !!this.on[i] })),
          pages: r.pages,
          current: this.current,
        }
      : null;
  }

  async apply() {
    const r = this.results;
    if (!r || !this.chosen) return;
    const areas = r.findings.filter((_, i) => this.on[i]).map((f) => ({ page: f.page, rects: f.rects }));
    await content.redactAreas(areas);
    if (!editor.error) this.close();
  }
}

export const finder = new Finder();
