<script lang="ts">
  import { editor } from "../lib/editor.svelte";
  import { session } from "../lib/stores.svelte";
  import CommentsPanel from "./CommentsPanel.svelte";
  import AttachmentsPanel from "./AttachmentsPanel.svelte";
  import OutlineEditor from "./OutlineEditor.svelte";
  import OutlineTree from "./OutlineTree.svelte";
  import Thumbnails from "./Thumbnails.svelte";
  import { t } from "../lib/i18n.svelte";

  type Tab = "thumbnails" | "outline" | "annotations" | "files";
  let tab = $state<Tab>("thumbnails");
  let editingOutline = $state(false);

  // Edits, undo and redo may change the outline.
  let seen = -1;
  $effect(() => {
    const v = editor.version;
    if (v !== seen && seen !== -1) void session.reloadOutline();
    seen = v;
  });

  // Prefer the outline when a document has one.
  let lastDoc = -1;
  $effect(() => {
    const doc = session.doc;
    if (doc && doc.id !== lastDoc) {
      lastDoc = doc.id;
      editingOutline = false;
      tab = session.outline.length ? "outline" : "thumbnails";
    }
  });
</script>

<aside class="sidebar" aria-label={t("Sidebar")}>
  <div class="tabs" role="tablist">
    <button role="tab" aria-selected={tab === "thumbnails"} class:active={tab === "thumbnails"} onclick={() => (tab = "thumbnails")}>
      {t("Thumbnails")}
    </button>
    <button role="tab" aria-selected={tab === "outline"} class:active={tab === "outline"} onclick={() => (tab = "outline")}>
      {t("Outline")}
    </button>
    <button role="tab" aria-selected={tab === "annotations"} class:active={tab === "annotations"} onclick={() => (tab = "annotations")}>
      {t("Comments")}
    </button>
    <button role="tab" aria-selected={tab === "files"} class:active={tab === "files"} onclick={() => (tab = "files")}>
      {t("Files")}
    </button>
  </div>
  <div class="body" role="tabpanel">
    {#if tab === "thumbnails"}
      <Thumbnails />
    {:else if tab === "annotations"}
      <CommentsPanel />
    {:else if tab === "files"}
      <AttachmentsPanel />
    {:else if editingOutline}
      <OutlineEditor onDone={() => (editingOutline = false)} />
    {:else if session.outline.length}
      <div class="outline">
        <div class="outline-bar"><button onclick={() => (editingOutline = true)}>{t("Edit Bookmarks")}</button></div>
        <div class="scroll"><OutlineTree items={session.outline} /></div>
      </div>
    {:else}
      <p class="empty">{t("This document has no outline.")}</p>
      {#if session.doc}<button class="add-first" onclick={() => (editingOutline = true)}>{t("Add Bookmarks…")}</button>{/if}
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
  .outline {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .outline-bar {
    display: flex;
    justify-content: flex-end;
    padding: 6px 6px 0;
  }
  .outline .scroll {
    flex: 1;
    height: auto;
  }
  .add-first {
    margin: 0 14px;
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
