<script lang="ts">
  import { session } from "../lib/stores.svelte";
  import AnnotationList from "./AnnotationList.svelte";
  import OutlineTree from "./OutlineTree.svelte";
  import Thumbnails from "./Thumbnails.svelte";

  type Tab = "thumbnails" | "outline" | "annotations";
  let tab = $state<Tab>("thumbnails");

  // Prefer the outline when a document has one.
  let lastDoc = -1;
  $effect(() => {
    const doc = session.doc;
    if (doc && doc.id !== lastDoc) {
      lastDoc = doc.id;
      tab = session.outline.length ? "outline" : "thumbnails";
    }
  });
</script>

<aside class="sidebar" aria-label="Sidebar">
  <div class="tabs" role="tablist">
    <button role="tab" aria-selected={tab === "thumbnails"} class:active={tab === "thumbnails"} onclick={() => (tab = "thumbnails")}>
      Thumbnails
    </button>
    <button role="tab" aria-selected={tab === "outline"} class:active={tab === "outline"} onclick={() => (tab = "outline")}>
      Outline
    </button>
    <button role="tab" aria-selected={tab === "annotations"} class:active={tab === "annotations"} onclick={() => (tab = "annotations")}>
      Annotations
    </button>
  </div>
  <div class="body" role="tabpanel">
    {#if tab === "thumbnails"}
      <Thumbnails />
    {:else if tab === "annotations"}
      <AnnotationList />
    {:else if session.outline.length}
      <div class="scroll"><OutlineTree items={session.outline} /></div>
    {:else}
      <p class="empty">This document has no outline.</p>
    {/if}
  </div>
</aside>

<style>
  .sidebar {
    width: 220px;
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
    min-height: 0;
  }
  .scroll {
    height: 100%;
    overflow: auto;
    padding: 6px;
  }
  .empty {
    color: var(--muted);
    padding: 14px;
    margin: 0;
  }
</style>
