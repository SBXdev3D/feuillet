<script lang="ts">
  import type { OutlineItem } from "../lib/api";
  import { viewer } from "../lib/viewer.svelte";
  import { t } from "../lib/i18n.svelte";
  import OutlineTree from "./OutlineTree.svelte";

  let { items, depth = 0 }: { items: OutlineItem[]; depth?: number } = $props();

  function go(e: MouseEvent, item: OutlineItem) {
    // On a parent row, clicking the title navigates; the chevron toggles.
    e.preventDefault();
    if (item.page !== null) viewer.goToPage(item.page);
  }
</script>

<ul class:nested={depth > 0}>
  {#each items as item, i (i)}
    <li>
      {#if item.children.length}
        <details open={depth === 0}>
          <summary>
            <button class="title" disabled={item.page === null} onclick={(e) => go(e, item)}>
              <span class="text">{item.title || t("Untitled")}</span>
              {#if item.page !== null}<span class="page">{item.page + 1}</span>{/if}
            </button>
          </summary>
          <OutlineTree items={item.children} depth={depth + 1} />
        </details>
      {:else}
        <button class="title leaf" disabled={item.page === null} onclick={(e) => go(e, item)}>
          <span class="text">{item.title || t("Untitled")}</span>
          {#if item.page !== null}<span class="page">{item.page + 1}</span>{/if}
        </button>
      {/if}
    </li>
  {/each}
</ul>

<style>
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  ul.nested {
    padding-left: 14px;
  }
  summary {
    display: flex;
    align-items: center;
    list-style: none;
    border-radius: var(--radius);
    padding-left: 4px;
  }
  summary::-webkit-details-marker {
    display: none;
  }
  summary::before {
    content: "";
    flex: none;
    width: 10px;
    height: 10px;
    background: currentColor;
    opacity: 0.45;
    clip-path: polygon(30% 15%, 75% 50%, 30% 85%);
    transition: transform 0.12s;
  }
  details[open] > summary::before {
    transform: rotate(90deg);
  }
  .title {
    flex: 1;
    width: 100%;
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 3px 8px 3px 4px;
    text-align: left;
  }
  .title.leaf {
    padding-left: 18px;
  }
  .title:disabled {
    opacity: 1;
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .page {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
</style>
