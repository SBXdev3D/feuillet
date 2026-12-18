<script lang="ts">
  import { session } from "../lib/stores.svelte";
  import { viewer, MIN_ZOOM, MAX_ZOOM } from "../lib/viewer.svelte";
  import { modKey } from "../lib/format";
  import { t } from "../lib/i18n.svelte";
  import { editor, isDrawTool, isMarkupTool, isRedactTool, isSignTool, type Tool } from "../lib/editor.svelte";

  let {
    sidebarOpen = $bindable(true),
    onInfo,
  }: { sidebarOpen?: boolean; onInfo: () => void } = $props();

  const doc = $derived(session.doc);
  const percent = $derived(Math.round(viewer.zoom * 100));

  // Page number box: shows the current page, accepts a page to jump to.
  let pageInput = $state("");
  let editingPage = $state(false);
  $effect(() => {
    if (!editingPage) pageInput = String(viewer.currentPage + 1);
  });

  function commitPage() {
    const n = Number.parseInt(pageInput, 10);
    if (doc && Number.isFinite(n)) viewer.goToPage(Math.min(doc.pageCount, Math.max(1, n)) - 1);
    editingPage = false;
    viewer.scroller?.focus({ preventScroll: true });
  }

  const presets = [0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4];

  // Tool groups. Markup and Draw remember the last style used in the group.
  const groups: { id: string; label: string; key: string; tool: () => Tool; active: (t: Tool) => boolean }[] = [
    { id: "select", label: "Select", key: "V", tool: () => "select", active: (t) => t === "select" },
    { id: "markup", label: "Markup", key: "H", tool: () => editor.lastMarkup, active: isMarkupTool },
    { id: "draw", label: "Draw", key: "D", tool: () => editor.lastDraw, active: isDrawTool },
    { id: "text", label: "Text box", key: "T", tool: () => "text", active: (t) => t === "text" },
    { id: "note", label: "Note", key: "N", tool: () => "note", active: (t) => t === "note" },
    { id: "edit", label: "Edit content", key: "E", tool: () => "edit", active: (t) => t === "edit" },
    { id: "image", label: "Image", key: "I", tool: () => "image", active: (t) => t === "image" },
    { id: "redact", label: "Redact", key: "R", tool: () => editor.lastRedact, active: isRedactTool },
    { id: "link", label: "Link", key: "L", tool: () => "link", active: (t) => t === "link" },
    { id: "fields", label: "Form fields", key: "F", tool: () => "fields", active: (t) => t === "fields" },
    { id: "sign", label: "Sign & stamp", key: "G", tool: () => editor.lastSign, active: isSignTool },
  ];
  const docState = $derived(editor.docState);

  function onZoomSelect(e: Event) {
    const value = (e.currentTarget as HTMLSelectElement).value;
    if (value === "auto" || value === "fit-width" || value === "fit-page") viewer.setMode(value);
    else if (value !== "current") viewer.setZoom(Number(value));
    viewer.scroller?.focus({ preventScroll: true });
  }
</script>

<header class="toolbar">
  <div class="left">
    <button
      class="icon"
      title={t("Toggle sidebar")}
      aria-label={t("Toggle sidebar")}
      aria-pressed={sidebarOpen}
      disabled={!doc}
      onclick={() => (sidebarOpen = !sidebarOpen)}
    >
      <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
        <rect x="1.5" y="2.5" width="13" height="11" rx="1.5" fill="none" stroke="currentColor" />
        <line x1="6" y1="2.5" x2="6" y2="13.5" stroke="currentColor" />
      </svg>
    </button>
    {#if doc}
      <span class="name" title={doc.path ?? ""}>{doc.fileName ?? t("Untitled")}</span>
    {/if}
  </div>

  {#if doc}
    <div class="center">
      <div class="pages">
        <input
          class="page-input"
          aria-label={t("Page number")}
          inputmode="numeric"
          bind:value={pageInput}
          onfocus={(e) => {
            editingPage = true;
            e.currentTarget.select();
          }}
          onblur={commitPage}
          onkeydown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
            if (e.key === "Escape") {
              editingPage = false;
              e.currentTarget.blur();
            }
          }}
        />
        <span class="of">/ {doc.pageCount}</span>
      </div>

      <span class="sep"></span>

      <div class="zoom">
        <button
          class="icon"
          title="{t("Zoom out")} ({modKey}−)"
          aria-label={t("Zoom out")}
          disabled={viewer.zoom <= MIN_ZOOM}
          onclick={() => viewer.zoomStep(-1)}
        >
          <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M3.5 8h9" stroke="currentColor" stroke-width="1.3" /></svg>
        </button>
        <select aria-label={t("Zoom")} onchange={onZoomSelect} value={viewer.mode === "custom" ? "current" : viewer.mode}>
          <option value="current" hidden>{percent}%</option>
          <option value="auto">{viewer.mode === "auto" ? `${percent}%` : t("Automatic")}</option>
          <option value="fit-width">{viewer.mode === "fit-width" ? `${percent}%` : t("Fit width")}</option>
          <option value="fit-page">{viewer.mode === "fit-page" ? `${percent}%` : t("Fit page")}</option>
          <hr />
          {#each presets as p (p)}
            <option value={p}>{p * 100}%</option>
          {/each}
        </select>
        <button
          class="icon"
          title="{t("Zoom in")} ({modKey}+)"
          aria-label={t("Zoom in")}
          disabled={viewer.zoom >= MAX_ZOOM}
          onclick={() => viewer.zoomStep(1)}
        >
          <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M3.5 8h9M8 3.5v9" stroke="currentColor" stroke-width="1.3" /></svg>
        </button>
      </div>

      <span class="sep"></span>

      <div class="tools" role="toolbar" aria-label={t("Tools")}>
        {#each groups as g (g.id)}
          <button
            class="icon"
            title="{t(g.label)} ({g.key})"
            aria-label={t(g.label)}
            aria-pressed={g.active(editor.tool)}
            onclick={() => editor.setTool(g.tool())}
          >
            <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" fill="none" stroke="currentColor" stroke-linejoin="round" stroke-linecap="round">
              {#if g.id === "select"}
                <path d="M4 2.5v10l2.6-2.5 1.8 4 1.7-.8-1.8-3.9h3.6z" />
              {:else if g.id === "markup"}
                <path d="M9.5 2.5l4 4-6 6h-4v-4z" /><path d="M2.5 14.5h11" />
              {:else if g.id === "draw"}
                <path d="M2.5 12c2-5 4-6 5.5-4.5S9 12 11 10.5s2.5-6 2.5-6" />
              {:else if g.id === "text"}
                <path d="M3.5 4V2.5h9V4M8 2.5v11M6 13.5h4" />
              {:else if g.id === "note"}
                <path d="M2.5 3.5h11v7h-6l-3 3v-3h-2z" />
              {:else if g.id === "edit"}
                <path d="M2.5 13.5h3l7.5-7.5-3-3-7.5 7.5z" /><path d="M8.5 4.5l3 3" />
              {:else if g.id === "image"}
                <rect x="2" y="3" width="12" height="10" rx="1" /><circle cx="5.75" cy="6.25" r="1.25" /><path d="M2.5 12l3.5-3.5 2.5 2.5 2-2 3.5 3.5" />
              {:else if g.id === "link"}
                <path d="M6.8 9.2a2.6 2.6 0 0 0 3.7 0l2.2-2.2a2.6 2.6 0 0 0-3.7-3.7l-.9.9" /><path d="M9.2 6.8a2.6 2.6 0 0 0-3.7 0L3.3 9a2.6 2.6 0 0 0 3.7 3.7l.9-.9" />
              {:else if g.id === "fields"}
                <rect x="2" y="3.5" width="12" height="4" rx="0.5" /><rect x="2" y="10" width="3.5" height="3.5" rx="0.5" /><path d="M7.5 11.75h6" />
              {:else if g.id === "sign"}
                <path d="M2.5 11.5c1.5-3 3-6 4-6s-1 5 .5 5 2-3 3-3-.5 2.5.5 2.5 1.5-1 2.5-1.5" /><path d="M2.5 14h11" />
              {:else}
                <rect x="2" y="5" width="12" height="6" rx="0.5" fill="currentColor" />
              {/if}
            </svg>
          </button>
        {/each}
      </div>
    </div>
  {/if}

  <div class="right">
    {#if doc}
      <button
        class="icon"
        title="{t("Find")} ({modKey}F)"
        aria-label={t("Find")}
        aria-pressed={viewer.search.open}
        onclick={() => (viewer.search.open ? viewer.closeSearch() : viewer.openSearch())}
      >
        <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
          <circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" />
          <line x1="10.5" y1="10.5" x2="14" y2="14" stroke="currentColor" stroke-linecap="round" />
        </svg>
      </button>
      <button class="icon" title={t("Document info")} aria-label={t("Document info")} onclick={onInfo}>
        <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
          <circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" />
          <path d="M8 7.2v4" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
          <circle cx="8" cy="5" r="0.8" fill="currentColor" />
        </svg>
      </button>
      <span class="sep"></span>
      <button class="icon" title="{t("Undo")} ({modKey}Z)" aria-label={t("Undo")} disabled={!docState?.canUndo || editor.busy} onclick={() => editor.undo()}>
        <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
          <path d="M5.5 3.5L2.5 6.5l3 3" /><path d="M2.5 6.5h7a4 4 0 0 1 0 8h-2" />
        </svg>
      </button>
      <button class="icon" title="{t("Redo")} (⇧{modKey}Z)" aria-label={t("Redo")} disabled={!docState?.canRedo || editor.busy} onclick={() => editor.redo()}>
        <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
          <path d="M10.5 3.5l3 3-3 3" /><path d="M13.5 6.5h-7a4 4 0 0 0 0 8h2" />
        </svg>
      </button>
      <button class:primary={session.dirty} disabled={!session.dirty} title="{t("Save")} ({modKey}S)" onclick={() => session.save()}>{t("Save")}</button>
      <span class="sep"></span>
      <button onclick={() => session.close()}>{t("Close")}</button>
    {/if}
    <button onclick={() => session.chooseFile()} disabled={session.busy} title="{t("Open")} ({modKey}O)">{t("Open…")}</button>
  </div>
</header>

<style>
  .toolbar {
    height: var(--bar);
    flex: none;
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: 12px;
    padding: 0 8px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
  }
  .left,
  .right,
  .center,
  .pages,
  .tools,
  .zoom {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .right {
    justify-content: flex-end;
  }
  .center {
    gap: 10px;
  }
  .zoom,
  .tools {
    gap: 2px;
  }
  .tools .icon[aria-pressed="true"] {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .icon {
    padding: 5px;
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  .icon:hover:not(:disabled),
  .icon[aria-pressed="true"] {
    color: var(--text);
  }
  .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .page-input {
    width: 44px;
    padding: 3px 6px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .of {
    color: var(--muted);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .sep {
    width: 1px;
    height: 18px;
    background: var(--line);
  }
  select {
    font: inherit;
    color: inherit;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--radius);
    padding: 3px 4px;
    min-width: 64px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  select:hover {
    background: var(--surface-hover);
  }
</style>
