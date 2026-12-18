<script lang="ts">
  // PDF/A Archive: checks the document against PDF/A-2b, the archiving
  // standard, and converts it as one undoable edit.
  import { onMount } from "svelte";
  import { editApi, errorMessage, type PdfaReport } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { session } from "../lib/stores.svelte";
  import { t, tn } from "../lib/i18n.svelte";
  import type { PdfaIssue } from "../lib/api";

  let { onClose }: { onClose: () => void } = $props();

  let report = $state<PdfaReport | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const blockers = $derived(report?.issues.filter((i) => !i.fixable) ?? []);
  const fixable = $derived(report?.issues.filter((i) => i.fixable) ?? []);

  // The engine words its issues in English; known ones are shown from here,
  // in the interface's language.
  const ISSUES: Record<string, string> = {
    encrypt: "the document is password-protected; remove the password first",
    version: "the file is a PDF version newer than 1.7",
    id: "the file has no identifier",
    xmp: "the metadata does not identify the file as PDF/A-2b",
    intent: "there is no output intent (colour profile) for the device colours used",
    cmyk: "CMYK colours are used without a CMYK output intent",
    javascript: "the document contains JavaScript",
    actions: "the document has actions PDF/A forbids, such as launching files or playing media",
    aa: "the document has additional actions (on opening, closing or fields)",
    embedded: "the document has attached files",
    "annot-kind": "the document has media, 3D or file attachment annotations",
    "annot-print": "some annotations are hidden or don't print",
    "annot-ap": "some annotations have no appearance to show",
    xfa: "the form includes an XFA form",
    "need-appearances": "the form asks readers to redraw its fields",
    external: "some content is stored outside the file",
    lzw: "some content uses LZW compression",
    "image-keys": "some images ask for smoothing or carry alternate versions",
    postscript: "the document contains PostScript or references to other files' pages",
    transfer: "some graphics states use transfer functions",
    layers: "the layer settings lack names or switch layers automatically",
  };
  function issueText(i: PdfaIssue): string {
    if (i.id.startsWith("font:")) {
      const name = i.id.slice(5);
      return i.fixable
        ? t("the font {name} is not embedded", { name })
        : t("the font {name} is not embedded, and no installed font can stand in for it", { name });
    }
    return ISSUES[i.id] ? t(ISSUES[i.id]!) : i.message;
  }

  async function check() {
    const doc = session.doc;
    if (!doc) return;
    error = null;
    await editor.settle();
    try {
      report = await editApi.pdfaCheck(doc.id);
    } catch (err) {
      error = errorMessage(err);
    }
  }

  onMount(() => void check());

  async function convert() {
    const doc = session.doc;
    if (!doc) return;
    busy = true;
    error = null;
    await editor.settle();
    try {
      const r = await editApi.pdfaConvert(doc.id);
      await editor.apply(r.state);
      editor.notice = t("Converted to PDF/A-2b. Save to keep it.");
      onClose();
    } catch (err) {
      error = errorMessage(err);
      busy = false;
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !busy && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && !busy && onClose()}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label={t("PDF/A Archive")} tabindex="-1">
    <h1>{t("PDF/A Archive")}</h1>
    <p class="lede">{t("PDF/A is the standard for keeping documents readable for decades: everything needed to show them is inside the file.")}</p>

    {#if !report && !error}
      <p class="muted">{t("Checking…")}</p>
    {:else if report}
      {#if report.issues.length === 0}
        <p class="status ok" role="status">{t("This document meets PDF/A-2b.")}</p>
      {:else}
        <p class="status" role="status">
          {#if report.claimed}
            {blockers.length
              ? t("The file claims PDF/A-{part}, but it doesn't meet PDF/A-2b:", { part: report.claimed.toLowerCase() })
              : t("The file claims PDF/A-{part}, but it doesn't meet PDF/A-2b yet. Converting fixes this:", { part: report.claimed.toLowerCase() })}
          {:else}
            {blockers.length ? t("This document doesn't meet PDF/A-2b:") : t("This document doesn't meet PDF/A-2b yet. Converting fixes this:")}
          {/if}
        </p>
        <ul class="issues">
          {#each blockers as issue (issue.id)}<li class="blocker">{issueText(issue)}</li>{/each}
          {#each fixable as issue (issue.id)}<li>{issueText(issue)}</li>{/each}
        </ul>
        {#if blockers.length}
          <p class="muted small">
            {tn(blockers.length, "Feuillet can't fix the first problem, so it can't convert this document.", "Feuillet can't fix the first {n} problems, so it can't convert this document.")}
          </p>
        {:else}
          <p class="muted small">
            {t("Converting embeds fonts, adds the sRGB colour profile and the PDF/A label, and removes scripts, attachments and actions that launch or play things. The pages look the same.")}
          </p>
        {/if}
      {/if}
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <div class="actions">
      <button onclick={onClose} disabled={busy}>{report?.issues.length === 0 ? t("Done") : t("Cancel")}</button>
      {#if report && report.issues.length > 0}
        <button class="primary" disabled={busy || blockers.length > 0} onclick={convert}>{busy ? t("Converting…") : t("Convert to PDF/A")}</button>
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
    width: min(460px, 100%);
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
  .status {
    margin: 0 0 6px;
    font-weight: 500;
  }
  .ok::before {
    content: "✓ ";
    color: var(--accent);
  }
  .issues {
    margin: 0 0 10px;
    padding-left: 20px;
  }
  .issues li {
    padding: 2px 0;
  }
  .blocker {
    color: var(--danger);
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
