<script lang="ts">
  import { session } from "../lib/stores.svelte";
  import OutlineTree from "./OutlineTree.svelte";
</script>

<aside class="sidebar" aria-label="Sidebar">
  <div class="tabs" role="tablist">
    <button role="tab" aria-selected="false" disabled title="Arrives with the viewer">Thumbnails</button>
    <button role="tab" aria-selected="true" class="active">Outline</button>
    <button role="tab" aria-selected="false" disabled title="Arrives with annotations">Annotations</button>
  </div>
  <div class="body">
    {#if session.outline.length}
      <OutlineTree items={session.outline} />
    {:else}
      <p class="empty">This document has no outline.</p>
    {/if}
  </div>
</aside>

<style>
  .sidebar {
    width: 260px;
    flex: none;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border-right: 1px solid var(--line);
    min-height: 0;
  }
  .tabs {
    display: flex;
    gap: 2px;
    padding: 6px;
    border-bottom: 1px solid var(--line);
  }
  .tabs button {
    flex: 1;
    padding: 3px 4px;
    font-size: 12px;
    color: var(--muted);
  }
  .tabs button.active {
    color: var(--text);
    background: var(--surface-hover);
  }
  .body {
    flex: 1;
    overflow: auto;
    padding: 6px;
  }
  .empty {
    color: var(--muted);
    padding: 8px;
    margin: 0;
  }
</style>
