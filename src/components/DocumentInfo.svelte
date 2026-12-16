<script lang="ts">
  import type { DocInfo } from "../lib/api";
  import { formatDate, pageSizeSummary } from "../lib/format";

  let { doc }: { doc: DocInfo } = $props();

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
        ["Location", doc.path],
      ] as [string, string | null][]
    ).filter((row): row is [string, string] => !!row[1]),
  );
</script>

<article class="sheet">
  <h1>{doc.metadata.title ?? doc.fileName ?? "Untitled"}</h1>
  <p class="lede">
    {doc.pageCount}
    {doc.pageCount === 1 ? "page" : "pages"}
    {#each sizes as [label, count], i (label)}
      <span class="size">{i === 0 ? " · " : ", "}{sizes.length > 1 ? `${count} × ` : ""}{label}</span>
    {/each}
  </p>

  <dl>
    {#each rows as [label, value] (label)}
      <dt>{label}</dt>
      <dd class:mono={label === "Location"}>{value}</dd>
    {/each}
  </dl>

  <p class="note">Page display arrives in the next build.</p>
</article>

<style>
  .sheet {
    width: min(640px, 100%);
    margin: 48px auto;
    padding: 40px 44px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: var(--shadow);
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
  .note {
    margin: 28px 0 0;
    font-size: 12px;
    color: var(--muted);
  }
</style>
