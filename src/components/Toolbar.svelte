<script lang="ts">
  import { session } from "../lib/stores.svelte";
  import { modKey } from "../lib/format";

  let { sidebarOpen = $bindable(true) }: { sidebarOpen?: boolean } = $props();
</script>

<header class="toolbar">
  <div class="left">
    <button
      class="icon"
      title="Toggle sidebar"
      aria-label="Toggle sidebar"
      aria-pressed={sidebarOpen}
      disabled={!session.doc}
      onclick={() => (sidebarOpen = !sidebarOpen)}
    >
      <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
        <rect x="1.5" y="2.5" width="13" height="11" rx="1.5" fill="none" stroke="currentColor" />
        <line x1="6" y1="2.5" x2="6" y2="13.5" stroke="currentColor" />
      </svg>
    </button>
    {#if session.doc}
      <span class="name" title={session.doc.path ?? ""}>{session.doc.fileName ?? "Untitled"}</span>
      <span class="meta">{session.doc.pageCount} {session.doc.pageCount === 1 ? "page" : "pages"}</span>
    {/if}
  </div>

  <div class="right">
    {#if session.doc}
      <button onclick={() => session.close()}>Close</button>
    {/if}
    <button onclick={() => session.chooseFile()} disabled={session.busy} title="Open ({modKey}O)">Open…</button>
  </div>
</header>

<style>
  .toolbar {
    height: var(--bar);
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 0 8px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
  }
  .left,
  .right {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .icon {
    padding: 5px;
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  .icon[aria-pressed="true"] {
    color: var(--text);
  }
  .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .meta {
    color: var(--muted);
    white-space: nowrap;
  }
</style>
