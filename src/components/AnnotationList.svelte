<script lang="ts">
  import { editApi, type PageAnnotations } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { KIND_LABELS } from "../lib/format";
  import { toView } from "../lib/geometry";
  import { viewer } from "../lib/viewer.svelte";

  let pages = $state<PageAnnotations[] | null>(null);
  let failed = $state(false);

  // Refetch after every change while the tab is open.
  $effect(() => {
    void editor.version;
    const doc = viewer.doc?.id;
    if (doc === undefined) return;
    let stale = false;
    editApi
      .allAnnots(doc)
      .then((result) => {
        if (!stale) {
          pages = result;
          failed = false;
        }
      })
      .catch(() => {
        if (!stale) failed = true;
      });
    return () => {
      stale = true;
    };
  });

  function reveal(p: PageAnnotations, index: number) {
    const a = p.annotations.find((x) => x.index === index);
    if (!a) return;
    const r = toView(p.geometry, a.rect);
    editor.setTool("select");
    editor.selected = { page: p.page, index };
    viewer.goToPage(p.page, r.y, r.x);
  }

  const total = $derived(pages?.reduce((n, p) => n + p.annotations.length, 0) ?? 0);
</script>

<div class="list">
  {#if failed}
    <p class="empty">Couldn't list the annotations.</p>
  {:else if pages === null}
    <p class="empty">Loading…</p>
  {:else if total === 0}
    <p class="empty">No annotations yet. Pick a tool in the top bar to add one.</p>
  {:else}
    {#each pages as p (p.page)}
      <h3>Page {p.page + 1}</h3>
      <ul>
        {#each p.annotations as a (a.index)}
          {@const selected = editor.selected?.page === p.page && editor.selected.index === a.index}
          <li>
            <button class:selected onclick={() => reveal(p, a.index)}>
              <span class="dot" style:background={a.color ?? "var(--muted)"}></span>
              <span class="text">
                <span class="kind">{KIND_LABELS[a.kind] ?? a.subtype}</span>
                {#if a.contents}<span class="contents">{a.contents}</span>{/if}
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/each}
  {/if}
</div>

<style>
  .list {
    height: 100%;
    overflow: auto;
    padding: 4px 6px 12px;
  }
  h3 {
    margin: 10px 6px 4px;
    font-size: 11px;
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li button {
    width: 100%;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 5px 6px;
    text-align: left;
  }
  li button.selected {
    background: var(--accent-soft);
  }
  .dot {
    flex: none;
    width: 10px;
    height: 10px;
    margin-top: 3px;
    border-radius: 3px;
    border: 1px solid rgba(0, 0, 0, 0.15);
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .contents {
    color: var(--muted);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    white-space: normal;
  }
  .empty {
    color: var(--muted);
    padding: 8px;
    margin: 0;
  }
</style>
