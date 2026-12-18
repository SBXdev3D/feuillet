<script lang="ts">
  // One tab per open document, and the side-by-side switch.
  import { session } from "../lib/stores.svelte";
  import { t } from "../lib/i18n.svelte";
</script>

<div class="tabbar" role="tablist" aria-label={t("Open documents")}>
  {#each session.tabs as tab (tab.doc.id)}
    {@const active = tab.doc.id === session.doc?.id}
    {@const name = tab.doc.fileName ?? t("Untitled")}
    <div class="tab" class:active class:beside={tab.doc.id === session.beside} title={tab.doc.path ?? name}>
      <button
        role="tab"
        aria-selected={active}
        class="name"
        onclick={() => session.activate(tab.doc.id)}
        onauxclick={(e) => e.button === 1 && void session.closeTab(tab.doc.id)}
      >
        {#if session.tabDirty(tab)}<span class="dot" aria-label={t("Unsaved changes")}>•</span>{/if}
        {name}
      </button>
      <button class="close" aria-label={t("Close {name}", { name })} title={t("Close")} onclick={() => session.closeTab(tab.doc.id)}>
        <svg viewBox="0 0 16 16" width="10" height="10" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" /></svg>
      </button>
    </div>
  {/each}
  <button
    class="side"
    class:on={session.beside !== null}
    aria-pressed={session.beside !== null}
    title={t("Show another open document beside this one")}
    onclick={() =>
      session.showBeside(session.beside === null ? (session.tabs.find((tab) => tab.doc.id !== session.doc?.id)?.doc.id ?? null) : null)}
  >
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" fill="none" stroke="currentColor">
      <rect x="1.5" y="2.5" width="13" height="11" rx="1" /><path d="M8 2.5v11" />
    </svg>
    {t("Side by Side")}
  </button>
</div>

<style>
  .tabbar {
    display: flex;
    align-items: stretch;
    gap: 2px;
    padding: 4px 6px 0;
    background: var(--canvas);
    border-bottom: 1px solid var(--line);
    overflow-x: auto;
    flex: none;
  }
  .tab {
    display: flex;
    align-items: center;
    max-width: 220px;
    min-width: 90px;
    border: 1px solid transparent;
    border-bottom: none;
    border-radius: var(--radius) var(--radius) 0 0;
    color: var(--muted);
  }
  .tab.active {
    background: var(--surface);
    border-color: var(--line);
    color: var(--text);
    margin-bottom: -1px;
  }
  .tab.beside .name {
    text-decoration: underline dotted;
  }
  .name {
    flex: 1;
    min-width: 0;
    padding: 4px 4px 4px 10px;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    background: none;
    color: inherit;
  }
  .dot {
    margin-right: 3px;
  }
  .close {
    padding: 3px 6px;
    background: none;
    color: inherit;
    opacity: 0.6;
  }
  .close:hover {
    opacity: 1;
  }
  .side {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px;
    font-size: 12px;
    color: var(--muted);
    white-space: nowrap;
  }
  .side.on {
    color: var(--text);
    background: var(--surface-hover);
  }
</style>
