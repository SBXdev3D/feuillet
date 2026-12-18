<script lang="ts">
  // Editing bookmarks: add, rename, reorder, nest, retarget and delete. Each
  // change is written at once and can be undone.
  import { tick } from "svelte";
  import { editApi } from "../lib/api";
  import { flatten, fromOutline, indent, insertAfter, outdent, remove, rename, setPage, shift, toBookmarks, type Node, type Path } from "../lib/bookmarks";
  import { editor } from "../lib/editor.svelte";
  import { session } from "../lib/stores.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { t } from "../lib/i18n.svelte";

  let { onDone }: { onDone: () => void } = $props();

  const tree = $derived(fromOutline(session.outline));
  const rows = $derived(flatten(tree));
  let selected = $state<Path | null>(null);
  let renaming = $state<Path | null>(null);
  let draft = $state("");

  const key = (p: Path | null) => (p ? p.join(".") : "");
  const sel = $derived(rows.find((r) => key(r.path) === key(selected)) ?? null);
  const current = $derived(viewer.currentPage);

  /** Writes `next` and selects `path` in it once the outline is read back. */
  async function commit(next: Node[], path: Path | null) {
    await editor.run(async (doc) => {
      await editor.apply(await editApi.setOutline(doc, toBookmarks(next)));
      await session.reloadOutline();
    });
    selected = path;
  }

  async function add() {
    const node: Node = { title: t("Page {n}", { n: current + 1 }), page: current, source: null, origPage: null, children: [] };
    const [next, path] = insertAfter(tree, selected, node);
    await commit(next, path);
    startRename(path, node.title);
  }

  async function startRename(path: Path, title: string) {
    selected = path;
    renaming = path;
    draft = title;
    await tick();
    const input = document.querySelector<HTMLInputElement>(".outline-editor input.rename");
    input?.focus();
    input?.select();
  }

  function finishRename() {
    const path = renaming;
    renaming = null;
    if (!path) return;
    const title = draft.trim();
    const row = rows.find((r) => key(r.path) === key(path));
    if (!row || !title || title === row.node.title) return;
    void commit(rename(tree, path, title), path);
  }

  const act = (f: (t: Node[], p: Path) => [Node[], Path]) => {
    if (!selected) return;
    const [next, path] = f(tree, selected);
    if (next !== tree) void commit(next, path);
  };
</script>

<div class="outline-editor">
  <div class="bar">
    <button onclick={add} disabled={editor.busy} title={t("Add a bookmark for page {n} below the selected one", { n: current + 1 })}>{t("Add Bookmark")}</button>
    <button class="done" onclick={onDone}>{t("Done")}</button>
  </div>
  <div class="rows" role="listbox" aria-label={t("Bookmarks")}>
    {#each rows as r (key(r.path))}
      {@const on = key(r.path) === key(selected)}
      <div
        class="row"
        class:on
        role="option"
        aria-selected={on}
        tabindex="-1"
        style:padding-left="{6 + r.depth * 14}px"
        onclick={() => (selected = r.path)}
        ondblclick={() => startRename(r.path, r.node.title)}
        onkeydown={(e) => e.key === "Enter" && startRename(r.path, r.node.title)}
      >
        {#if key(renaming) === key(r.path)}
          <input
            class="rename"
            bind:value={draft}
            aria-label={t("Bookmark title")}
            onblur={finishRename}
            onkeydown={(e) => {
              e.stopPropagation();
              if (e.key === "Enter") finishRename();
              else if (e.key === "Escape") renaming = null;
            }}
          />
        {:else}
          <span class="title">{r.node.title || t("Untitled")}</span>
        {/if}
        <span class="page">{r.node.page === null ? "–" : r.node.page + 1}</span>
      </div>
    {:else}
      <p class="empty">{t("No bookmarks. Add one for the page you're on.")}</p>
    {/each}
  </div>
  {#if sel}
    <div class="actions" role="toolbar" aria-label={t("Selected bookmark")}>
      <button title={t("Move up")} aria-label={t("Move up")} disabled={editor.busy} onclick={() => act((t, p) => shift(t, p, -1))}>↑</button>
      <button title={t("Move down")} aria-label={t("Move down")} disabled={editor.busy} onclick={() => act((t, p) => shift(t, p, 1))}>↓</button>
      <button title={t("Move out of its parent")} aria-label={t("Outdent")} disabled={editor.busy || sel.depth === 0} onclick={() => act(outdent)}>←</button>
      <button title={t("Put under the bookmark above")} aria-label={t("Indent")} disabled={editor.busy} onclick={() => act(indent)}>→</button>
      <button title={t("Rename")} disabled={editor.busy} onclick={() => startRename(sel.path, sel.node.title)}>{t("Rename")}</button>
      <button
        title={t("Point it at page {n}, the page you're on", { n: current + 1 })}
        disabled={editor.busy || sel.node.page === current}
        onclick={() => void commit(setPage(tree, sel.path, current), sel.path)}>{t("Use p. {n}", { n: current + 1 })}</button
      >
      <button
        class="danger"
        title={t("Delete it and the bookmarks under it")}
        disabled={editor.busy}
        onclick={() => {
          const p = sel.path;
          selected = null;
          void commit(remove(tree, p), null);
        }}>{t("Delete")}</button
      >
    </div>
  {/if}
</div>

<style>
  .outline-editor {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .bar {
    display: flex;
    gap: 4px;
    padding: 6px;
  }
  .bar .done {
    margin-left: auto;
  }
  .rows {
    flex: 1;
    overflow: auto;
    padding: 0 6px 6px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-top: 3px;
    padding-bottom: 3px;
    padding-right: 6px;
    border-radius: var(--radius);
    cursor: default;
  }
  .row.on {
    background: var(--accent-soft);
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rename {
    flex: 1;
    min-width: 0;
    padding: 1px 4px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
  }
  .page {
    font-size: 11px;
    color: var(--muted);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    padding: 6px;
    border-top: 1px solid var(--line);
  }
  .actions button {
    padding: 2px 6px;
    font-size: 12px;
  }
  .danger {
    color: var(--danger);
  }
  .empty {
    color: var(--muted);
    padding: 8px;
    margin: 0;
  }
</style>
