<script lang="ts">
  // Recognize Text (OCR): makes scanned pages searchable and selectable with
  // an invisible text layer. The models are downloaded the first time.
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { editApi, errorMessage, type OcrProgress } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { parsePageRanges } from "../lib/ranges";
  import { session } from "../lib/stores.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { num, t, tn } from "../lib/i18n.svelte";

  let { onClose }: { onClose: () => void } = $props();

  const count = $derived(viewer.doc?.pageCount ?? 0);
  const current = viewer.currentPage;
  let installed = $state<boolean | null>(null);
  let bytes = $state(0);
  let which = $state<"all" | "current" | "range">("all");
  let range = $state("");
  let skipText = $state(true);
  let running = $state<"download" | "recognize" | null>(null);
  let progress = $state<OcrProgress | null>(null);
  let error = $state<string | null>(null);

  const mb = (n: number) => t("{size} MB", { size: num(n / 1e6, 1, true) });
  const pages = $derived.by((): number[] | string => {
    if (which === "all") return Array.from({ length: count }, (_, i) => i);
    if (which === "current") return [current];
    return parsePageRanges(range, count);
  });

  onMount(() => {
    void editApi.ocrStatus().then((s) => {
      installed = s.installed;
      bytes = s.bytes;
    });
    const stop = listen<OcrProgress>("feuillet://ocr-progress", (e) => (progress = e.payload));
    return () => void stop.then((f) => f());
  });

  async function download() {
    running = "download";
    progress = null;
    error = null;
    try {
      await editApi.ocrDownload();
      installed = true;
    } catch (err) {
      const msg = errorMessage(err);
      if (msg !== "cancelled") error = msg;
    } finally {
      running = null;
    }
  }

  async function recognize() {
    const list = pages;
    const doc = session.doc;
    if (typeof list === "string" || !doc) return;
    running = "recognize";
    progress = null;
    error = null;
    await editor.settle();
    try {
      const r = await editApi.ocrRun(doc.id, list, skipText);
      if (r.state) await editor.apply(r.state);
      const skipped = r.skipped
        ? " " + tn(r.skipped, "{n} page already had text and was left alone.", "{n} pages already had text and were left alone.")
        : "";
      editor.notice = r.words
        ? tn(r.words, "Recognized {n} word on {pages}.{skipped} Save to keep it.", "Recognized {n} words on {pages}.{skipped} Save to keep it.", {
            pages: tn(r.pages, "{n} page", "{n} pages"),
            skipped,
          })
        : t("No text was found.{skipped}", { skipped });
      onClose();
    } catch (err) {
      const msg = errorMessage(err);
      if (msg !== "cancelled") error = msg;
    } finally {
      running = null;
    }
  }

  function close() {
    if (running) void editApi.ocrCancel();
    else onClose();
  }

  const fraction = $derived(progress && progress.total ? progress.done / progress.total : 0);
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && !running && onClose()}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label={t("Recognize Text")} tabindex="-1">
    <h1>{t("Recognize Text")}</h1>
    <p class="lede">{t("Makes scanned pages searchable and lets you select and copy their text. The pages look the same.")}</p>

    {#if installed === null}
      <p class="muted">{t("Checking…")}</p>
    {:else if !installed}
      <p>
        {t("Text recognition needs its models ({size}), downloaded once from Feuillet's releases on GitHub. They read the Latin alphabet: English, French, Spanish, German and the like.", { size: mb(bytes) })}
      </p>
      <p class="muted small">{t("The models come from the Ocrs project, trained on Google Research's HierText dataset, and are licensed CC BY-SA 4.0.")}</p>
    {:else}
      <label class="row"><input type="radio" bind:group={which} value="all" disabled={!!running} /> {t("All pages ({count})", { count })}</label>
      <label class="row"><input type="radio" bind:group={which} value="current" disabled={!!running} /> {t("Current page ({n})", { n: current + 1 })}</label>
      <label class="row">
        <input type="radio" bind:group={which} value="range" disabled={!!running} />
        {t("Pages")}
        <input class="range" bind:value={range} placeholder="1-3, 8, 10-" aria-label={t("Page ranges")} disabled={!!running} onfocus={() => (which = "range")} />
      </label>
      {#if which === "range" && range.trim() && typeof pages === "string"}<p class="error">{pages}</p>{/if}
      <label class="row check">
        <input type="checkbox" bind:checked={skipText} disabled={!!running} />
        <span>{t("Skip pages that already have text")}<small>{t("Pages that aren't scans keep their own text untouched.")}</small></span>
      </label>
    {/if}

    {#if running}
      <div class="progress" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(fraction * 100)}>
        <div class="bar" style:width="{fraction * 100}%"></div>
      </div>
      <p class="muted small" role="status">
        {#if running === "download"}
          {progress ? t("Downloading… {done} of {total}", { done: mb(progress.done), total: mb(progress.total) }) : t("Downloading…")}
        {:else if progress?.page != null}
          {t("Reading page {page} ({done} of {total})…", { page: progress.page + 1, done: progress.done + 1, total: progress.total })}
        {:else}
          {t("Starting…")}
        {/if}
      </p>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <div class="actions">
      <button onclick={close}>{t("Cancel")}</button>
      {#if installed === false}
        <button class="primary" disabled={!!running} onclick={download}>{t("Download {size}", { size: mb(bytes) })}</button>
      {:else if installed}
        <button class="primary" disabled={!!running || typeof pages === "string"} onclick={recognize}>{t("Recognize Text")}</button>
      {/if}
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
    width: min(440px, 100%);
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
  .lede,
  .muted {
    color: var(--muted);
  }
  .lede {
    margin: 0 0 14px;
  }
  .small {
    font-size: 12px;
  }
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 5px 0;
  }
  .check {
    align-items: flex-start;
    margin-top: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }
  .check span {
    display: flex;
    flex-direction: column;
  }
  small {
    color: var(--muted);
  }
  .range {
    flex: 1;
    padding: 3px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
  }
  .progress {
    height: 6px;
    margin-top: 14px;
    border-radius: 3px;
    background: var(--line);
    overflow: hidden;
  }
  .bar {
    height: 100%;
    background: var(--accent);
    transition: width 0.2s;
  }
  .error {
    color: var(--danger);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
</style>
