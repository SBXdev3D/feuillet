<script lang="ts">
  import type { DocInfo } from "../lib/api";
  import { formatDate, pageSizeSummary } from "../lib/format";
  import { t, tn } from "../lib/i18n.svelte";

  let { doc, onClose, onSanitize }: { doc: DocInfo; onClose: () => void; onSanitize?: () => void } = $props();

  const sizes = $derived(pageSizeSummary(doc.pages));
  const rows = $derived(
    (
      [
        ["Title", doc.metadata.title],
        ["Author", doc.metadata.author],
        ["Subject", doc.metadata.subject],
        ["Keywords", doc.metadata.keywords],
        ["Created", doc.metadata.created && formatDate(doc.metadata.created)],
        ["Modified", doc.metadata.modified && formatDate(doc.metadata.modified)],
        ["Application", doc.metadata.creator],
        ["PDF producer", doc.metadata.producer],
        ["PDF version", doc.pdfVersion],
        ["file|Location", doc.path],
      ] as [string, string | null][]
    ).filter((row): row is [string, string] => !!row[1]),
  );
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && onClose()}>
<div class="sheet" role="dialog" aria-modal="true" aria-label={t("Document info")} tabindex="-1">
  <h1>{doc.metadata.title ?? doc.fileName ?? t("Untitled")}</h1>
  <p class="lede">
    {tn(doc.pageCount, "{n} page", "{n} pages")}
    {#each sizes as [label, count], i (label)}
      <span class="size">{i === 0 ? " · " : ", "}{sizes.length > 1 ? `${count} × ` : ""}{label}</span>
    {/each}
  </p>

  <dl>
    {#each rows as [label, value] (label)}
      <dt>{t(label)}</dt>
      <dd class:mono={label === "file|Location"}>{value}</dd>
    {/each}
  </dl>

  <div class="actions">
    {#if onSanitize}
      <button onclick={onSanitize}>{t("Remove Hidden Data…")}</button>
    {/if}
    <button onclick={onClose}>{t("Done")}</button>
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
    width: min(560px, 100%);
    max-height: 100%;
    overflow: auto;
    padding: 40px 44px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.18);
  }
  h1 {
    margin: 0 0 4px;
    font-size: 20px;
    font-weight: 600;
    letter-spacing: -0.01em;
    overflow-wrap: anywhere;
  }
  .lede {
    margin: 0 0 28px;
    color: var(--muted);
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 8px 24px;
    margin: 0;
    padding-top: 20px;
    border-top: 1px solid var(--line);
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .mono {
    font-size: 12px;
    color: var(--muted);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 24px;
  }
</style>
