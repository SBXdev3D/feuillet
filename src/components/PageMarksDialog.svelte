<script lang="ts">
  // Headers, footers, page numbers and a watermark, added to every chosen
  // page. Applying again replaces what was added before.
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { listen } from "@tauri-apps/api/event";
  import { type Band, type Bates, type BatesDone, type PageMarks, contentApi, errorMessage } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { parsePageRanges } from "../lib/ranges";
  import { session } from "../lib/stores.svelte";
  import { i18n, t, tn } from "../lib/i18n.svelte";

  let { onClose }: { onClose: () => void } = $props();

  const blank = (): Band => ({ left: "", center: "", right: "" });
  let header = $state(blank());
  let footer = $state<Band>({ left: "", center: "{page}", right: "" });
  let size = $state(10);
  let color = $state("#000000");
  let margin = $state(28);
  let firstNumber = $state(1);
  let range = $state("");
  let watermarkOn = $state(false);
  let watermark = $state({ text: t("DRAFT"), size: 96, color: "#e5484d", opacity: 0.25, angle: 45, behind: true });
  let error = $state<string | null>(null);
  let busy = $state(false);
  let bates = $state<Bates>(JSON.parse(localStorage.getItem("feuillet.bates") ?? "null") ?? { prefix: "", suffix: "", digits: 6, start: 1 });
  const usesBates = $derived([header, footer].some((b) => [b.left, b.center, b.right].some((s) => s.includes("{bates}"))));
  const batesSample = $derived(`${bates.prefix}${String(Math.max(0, bates.start || 0)).padStart(bates.digits || 1, "0")}${bates.suffix}`);
  /** Several files: progress, then what each got. */
  let batch = $state<{ done: number; total: number } | null>(null);
  let results = $state<BatesDone[] | null>(null);

  const presets: [string, () => void][] = [
    ["Page numbers", () => ((footer = { left: "", center: "{page}", right: "" }), (header = blank()))],
    ["Page X of Y", () => ((footer = { left: "", center: t("Page {page} of {pages}"), right: "" }), (header = blank()))],
    ["File and date", () => ((header = { left: "{file}", center: "", right: "{date}" }), (footer = { left: "", center: "", right: "{page}" }))],
    ["Bates number", () => ((footer = { left: "", center: "", right: "{bates}" }), (header = blank()))],
  ];

  /** Fills the tokens the app knows; the engine fills {page} and {pages}. */
  function fill(s: string): string {
    const doc = session.doc;
    const date = new Date().toLocaleDateString(i18n.locale);
    return s
      .replaceAll("{date}", date)
      .replaceAll("{file}", doc?.fileName ?? t("Untitled"))
      .replaceAll("{title}", doc?.metadata.title ?? doc?.fileName ?? "");
  }
  const filled = (b: Band): Band => ({ left: fill(b.left), center: fill(b.center), right: fill(b.right) });

  async function apply() {
    const doc = session.doc;
    if (!doc) return;
    let pages: number[] = [];
    if (range.trim()) {
      const parsed = parsePageRanges(range, doc.pageCount);
      if (typeof parsed === "string") {
        error = parsed;
        return;
      }
      pages = parsed;
    }
    const marks: PageMarks = {
      header: filled(header),
      footer: filled(footer),
      size,
      color,
      margin,
      firstNumber,
      watermark: watermarkOn ? { ...watermark, text: fill(watermark.text) } : null,
      pages,
      bates: usesBates ? { ...bates } : null,
    };
    if (usesBates) localStorage.setItem("feuillet.bates", JSON.stringify(bates));
    busy = true;
    error = null;
    await editor.run(async (id) => {
      const res = await contentApi.addPageMarks(id, marks);
      await editor.apply(res.state);
      editor.notice = tn(
        res.value,
        "Added to {n} page. Apply again to change them, or remove them from the same dialog.",
        "Added to {n} pages. Apply again to change them, or remove them from the same dialog.",
      );
    });
    busy = false;
    if (editor.error) error = editor.error;
    else onClose();
  }

  /** Bates-numbers several PDFs into a folder, the counter running on. */
  async function numberFiles() {
    error = null;
    const picked = await openDialog({ multiple: true, directory: false, filters: [{ name: "PDF", extensions: ["pdf"] }] });
    const inputs = Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
    if (!inputs.length) return;
    const folder = await openDialog({ directory: true, multiple: false, title: t("Choose a folder for the numbered copies") });
    if (typeof folder !== "string") return;
    await runBatch(inputs, folder);
  }

  async function runBatch(inputs: string[], folder: string) {
    // Each file fills {file} itself; the date is today's for all of them.
    const date = new Date().toLocaleDateString(i18n.locale);
    const dated = (b: Band): Band => ({ left: b.left.replaceAll("{date}", date), center: b.center.replaceAll("{date}", date), right: b.right.replaceAll("{date}", date) });
    // Without {bates} anywhere, put it at the bottom right.
    const foot = usesBates || footer.right.trim() ? footer : { ...footer, right: "{bates}" };
    const marks: PageMarks = {
      header: dated(header),
      footer: dated(foot),
      size,
      color,
      margin,
      firstNumber,
      watermark: watermarkOn ? { ...watermark } : null,
      pages: [],
      bates: { ...bates },
    };
    localStorage.setItem("feuillet.bates", JSON.stringify(bates));
    busy = true;
    batch = { done: 0, total: inputs.length };
    const stop = await listen<[number, number]>("feuillet://bates-progress", (e) => (batch = { done: e.payload[0], total: e.payload[1] }));
    try {
      results = await contentApi.batesFiles(inputs, folder, marks);
      bates.start += results.reduce((n, r) => n + r.pages, 0);
      localStorage.setItem("feuillet.bates", JSON.stringify(bates));
    } catch (err) {
      error = errorMessage(err);
    }
    stop();
    batch = null;
    busy = false;
  }

  // Scripted runs number files without the pickers.
  $effect(() => {
    if (!import.meta.env.DEV) return;
    const run = (e: Event) => {
      const { inputs, folder } = (e as CustomEvent<{ inputs: string[]; folder: string }>).detail;
      void runBatch(inputs, folder);
    };
    window.addEventListener("feuillet-smoke-bates", run);
    return () => window.removeEventListener("feuillet-smoke-bates", run);
  });

  async function remove() {
    busy = true;
    await editor.run(async (id) => {
      const res = await contentApi.removePageMarks(id);
      await editor.apply(res.state);
      editor.notice = res.value
        ? t("Removed the headers, footers and watermarks Feuillet added.")
        : t("No headers, footers or watermarks added by Feuillet were found.");
    });
    busy = false;
    onClose();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label={t("Headers, footers and watermark")} tabindex="-1">
    <h1>{t("Headers, Footers & Watermark")}</h1>
    <p class="lede">
      {t("Use")} <code>{"{page}"}</code>, <code>{"{pages}"}</code>, <code>{"{date}"}</code>, <code>{"{file}"}</code>
      {t("or")}
      <code>{"{title}"}</code>
      {t("in the text.")}
      <code>{"{bates}"}</code>
      {t("adds a Bates number.")}
    </p>
    <div class="presets">
      {#each presets as [label, run] (label)}
        <button onclick={run}>{t(label)}</button>
      {/each}
    </div>

    {#each [["Header", header], ["Footer", footer]] as [label, band] (label)}
      {@const b = band as Band}
      <fieldset class="band">
        <legend>{t(label as string)}</legend>
        <input bind:value={b.left} placeholder={t("Left")} aria-label={t("{band} left", { band: t(label as string) })} />
        <input bind:value={b.center} placeholder={t("Centre")} aria-label={t("{band} centre", { band: t(label as string) })} />
        <input bind:value={b.right} placeholder={t("Right")} aria-label={t("{band} right", { band: t(label as string) })} />
      </fieldset>
    {/each}

    <div class="row">
      <label>{t("Size")} <input type="number" min="4" max="200" bind:value={size} /> pt</label>
      <label>{t("Colour")} <input type="color" bind:value={color} /></label>
      <label>{t("Margin")} <input type="number" min="0" max="300" bind:value={margin} /> pt</label>
      <label>{t("Start at")} <input type="number" min="0" bind:value={firstNumber} /></label>
    </div>

    <fieldset class="bates">
      <legend>{t("Bates number")}</legend>
      <div class="row">
        <label>{t("Prefix")} <input class="short" bind:value={bates.prefix} maxlength="40" /></label>
        <label>{t("Digits")} <input type="number" min="1" max="12" bind:value={bates.digits} /></label>
        <label>{t("Start at")} <input class="num" type="number" min="0" bind:value={bates.start} aria-label={t("Bates start")} /></label>
        <label>{t("Suffix")} <input class="short" bind:value={bates.suffix} maxlength="40" /></label>
      </div>
      <p class="hint">
        {t("First number: {sample}", { sample: batesSample })}
        <button class="link" onclick={numberFiles} disabled={busy}>{t("Number Several Files…")}</button>
      </p>
      {#if batch}
        <p class="hint" role="status">{t("Numbering file {n} of {total}…", { n: batch.done + 1, total: batch.total })}</p>
      {/if}
      {#if results}
        <ul class="results" aria-label={t("Numbered files")}>
          {#each results as r (r.output)}
            <li><span>{r.output.split(/[\\/]/).pop()}</span> <span>{r.first} – {r.last}</span></li>
          {/each}
        </ul>
        <p class="hint">{t("Saved in the chosen folder. The next number is {sample}.", { sample: batesSample })}</p>
      {/if}
    </fieldset>

    <fieldset>
      <legend><label><input type="checkbox" bind:checked={watermarkOn} /> {t("Watermark")}</label></legend>
      {#if watermarkOn}
        <div class="row">
          <input class="wide" bind:value={watermark.text} aria-label={t("Watermark text")} />
          <label>{t("Size")} <input type="number" min="4" max="400" bind:value={watermark.size} /></label>
          <label>{t("Colour")} <input type="color" bind:value={watermark.color} /></label>
        </div>
        <div class="row">
          <label>{t("Opacity")} <input type="range" min="0.05" max="1" step="0.05" bind:value={watermark.opacity} /></label>
          <label>{t("Angle")} <input type="number" min="-180" max="180" bind:value={watermark.angle} />°</label>
          <label><input type="checkbox" bind:checked={watermark.behind} /> {t("Behind the content")}</label>
        </div>
      {/if}
    </fieldset>

    <div class="row">
      <label class="grow">{t("Pages")} <input bind:value={range} placeholder={t("All, or e.g. 2-10, 12")} /></label>
    </div>

    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}

    <div class="actions">
      <button class="left" onclick={remove} disabled={busy}>{t("Remove Added Marks")}</button>
      <button onclick={onClose}>{t("Cancel")}</button>
      <button class="primary" onclick={apply} disabled={busy}>{t("Apply")}</button>
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 10;
    display: grid;
    place-items: center;
    padding: 24px;
    background: rgba(0, 0, 0, 0.18);
  }
  .sheet {
    width: min(600px, 100%);
    max-height: 100%;
    overflow: auto;
    padding: 28px 32px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.18);
  }
  h1 {
    margin: 0 0 6px;
    font-size: 20px;
    font-weight: 600;
  }
  .lede {
    margin: 0 0 12px;
    color: var(--muted);
  }
  code {
    font-size: 12px;
  }
  .hint {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: 12px;
  }
  .short {
    width: 90px;
  }
  .num {
    width: 110px;
  }
  .link {
    border: none;
    background: none;
    color: var(--accent);
    padding: 0 4px;
    font-size: 12px;
  }
  .results {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    max-height: 140px;
    overflow: auto;
    font-size: 12px;
  }
  .results li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 3px 0;
    border-bottom: 1px solid var(--line);
  }
  .presets {
    display: flex;
    gap: 6px;
    margin-bottom: 12px;
  }
  fieldset {
    margin: 0 0 12px;
    padding: 8px 0 0;
    border: 0;
    border-top: 1px solid var(--line);
  }
  legend {
    padding: 0 6px 0 0;
    font-weight: 600;
  }
  .band {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: 6px;
  }
  input:not([type="checkbox"]):not([type="color"]):not([type="range"]) {
    padding: 5px 7px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
    min-width: 0;
  }
  input[type="number"] {
    width: 64px;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    margin-bottom: 10px;
  }
  label {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .grow {
    flex: 1;
  }
  .grow input,
  .wide {
    flex: 1;
  }
  .error {
    color: var(--danger);
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 16px;
  }
  .actions .left {
    margin-right: auto;
  }
</style>
