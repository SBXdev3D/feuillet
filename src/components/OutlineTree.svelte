<script lang="ts">
  import type { OutlineItem } from "../lib/api";
  import OutlineTree from "./OutlineTree.svelte";

  let { items, depth = 0 }: { items: OutlineItem[]; depth?: number } = $props();
</script>

<ul class:nested={depth > 0}>
  {#each items as item, i (i)}
    <li>
      {#if item.children.length}
        <details open={depth === 0}>
          <summary>
            <span class="title">{item.title || "Untitled"}</span>
            {#if item.page !== null}<span class="page">{item.page + 1}</span>{/if}
          </summary>
          <OutlineTree items={item.children} depth={depth + 1} />
        </details>
      {:else}
        <div class="row">
          <span class="title">{item.title || "Untitled"}</span>
          {#if item.page !== null}<span class="page">{item.page + 1}</span>{/if}
        </div>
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
  summary,
  .row {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 3px 8px 3px 4px;
    border-radius: var(--radius);
  }
  .row {
    padding-left: 18px;
  }
  summary {
    list-style: none;
  }
  summary::-webkit-details-marker {
    display: none;
  }
  summary::before {
    content: "";
    flex: none;
    width: 10px;
    height: 10px;
    align-self: center;
    background: currentColor;
    opacity: 0.45;
    clip-path: polygon(30% 15%, 75% 50%, 30% 85%);
    transition: transform 0.12s;
  }
  details[open] > summary::before {
    transform: rotate(90deg);
  }
  summary:hover,
  .row:hover {
    background: var(--surface-hover);
  }
  .title {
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
