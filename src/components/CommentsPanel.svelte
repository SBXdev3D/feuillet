<script lang="ts">
  // Every annotation with its replies, filtered by type and author.
  import { save as saveDialog } from "@tauri-apps/plugin-dialog";
  import { editApi, errorMessage, type Annotation, type PageAnnotations } from "../lib/api";
  import { matches, threads, kindLabel, toCsv, toMarkdown, type Filter, type Thread } from "../lib/comments";
  import { editor } from "../lib/editor.svelte";
  import { formatDate } from "../lib/format";
  import { toView } from "../lib/geometry";
  import { viewer } from "../lib/viewer.svelte";

  let pages = $state<PageAnnotations[] | null>(null);
  let failed = $state(false);
  let filter = $state<Filter>({ kind: "", author: "" });
  let replying = $state<{ page: number; index: number } | null>(null);
  let draft = $state("");
  let naming = $state(false);
  let nameDraft = $state("");
  let notice = $state<string | null>(null);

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

  const all = $derived(pages ? threads(pages) : []);
  const shown = $derived(all.filter((t) => matches(t, filter)));
  const kinds = $derived([...new Set(all.map((t) => kindLabel(t.root)))].sort());
  const authors = $derived.by(() => {
    const names = new Set<string>();
    let unnamed = false;
    for (const t of all) {
      for (const a of [t.root, ...t.replies.map((r) => r.a)]) {
        if (a.author) names.add(a.author);
        else unnamed = true;
      }
    }
    return { names: [...names].sort((a, b) => a.localeCompare(b)), unnamed };
  });

  function reveal(page: number, a: Annotation) {
    const p = pages?.find((x) => x.page === page);
    if (!p) return;
    const r = toView(p.geometry, a.rect);
    editor.setTool("select");
    editor.selected = { page, index: a.index };
    viewer.goToPage(page, r.y, r.x);
  }

  function startReply(t: Thread, to: Annotation) {
    replying = { page: t.page, index: to.index };
    draft = "";
  }

  async function sendReply() {
    const r = replying;
    const text = draft.trim();
    if (!r || !text) return;
    replying = null;
    await editor.reply(r.page, r.index, text);
  }

  async function exportComments() {
    const title = (viewer.doc?.fileName ?? "Document").replace(/\.pdf$/i, "");
    const path = await saveDialog({
      defaultPath: `${title} comments.md`,
      filters: [
        { name: "Markdown", extensions: ["md"] },
        { name: "CSV (spreadsheet)", extensions: ["csv"] },
      ],
    });
    if (!path) return;
    try {
      const text = /\.csv$/i.test(path) ? toCsv(shown) : toMarkdown(title, shown);
      await editApi.writeTextFile(path, text);
      notice = `Exported ${shown.length} ${shown.length === 1 ? "thread" : "threads"}.`;
    } catch (err) {
      notice = errorMessage(err);
    }
  }

  function saveName() {
    naming = false;
    void editor.setAuthor(nameDraft);
  }

  const isSelected = (page: number, a: Annotation) => editor.selected?.page === page && editor.selected.index === a.index;
  const when = (a: Annotation) => (a.modified ? formatDate(a.modified) : "");
</script>

<div class="panel">
  <div class="bar">
    <select aria-label="Type" bind:value={filter.kind}>
      <option value="">All types</option>
      {#each kinds as k (k)}<option value={k}>{k}</option>{/each}
    </select>
    <select aria-label="Author" bind:value={filter.author}>
      <option value="">All authors</option>
      {#each authors.names as n (n)}<option value={n}>{n}</option>{/each}
      {#if authors.unnamed}<option value="-">No author</option>{/if}
    </select>
    <button onclick={exportComments} disabled={!shown.length} title="Export the comments shown, as Markdown or CSV">Export…</button>
  </div>
  <div class="me">
    {#if naming}
      <!-- svelte-ignore a11y_autofocus -->
      <input
        bind:value={nameDraft}
        autofocus
        aria-label="Your name"
        placeholder="Your name"
        onkeydown={(e) => {
          if (e.key === "Enter") saveName();
          else if (e.key === "Escape") naming = false;
        }}
        onblur={saveName}
      />
    {:else}
      <span>Commenting as <strong>{editor.author || "no name"}</strong></span>
      <button
        class="link"
        onclick={() => {
          nameDraft = editor.author;
          naming = true;
        }}>Change</button
      >
    {/if}
  </div>
  {#if notice}<p class="notice" role="status">{notice}</p>{/if}

  <div class="list">
    {#if failed}
      <p class="empty">Couldn't list the comments.</p>
    {:else if pages === null}
      <p class="empty">Loading…</p>
    {:else if !all.length}
      <p class="empty">No comments yet. Pick a tool in the top bar to add one.</p>
    {:else if !shown.length}
      <p class="empty">No comments match these filters.</p>
    {:else}
      {#each shown as t, i (`${t.page}:${t.root.index}`)}
        {#if i === 0 || shown[i - 1]!.page !== t.page}<h3>Page {t.page + 1}</h3>{/if}
        <div class="thread">
          <button class="item" class:selected={isSelected(t.page, t.root)} onclick={() => reveal(t.page, t.root)}>
            <span class="dot" style:background={t.root.color ?? "var(--muted)"}></span>
            <span class="text">
              <span class="head"><span class="kind">{kindLabel(t.root)}</span>{#if t.root.author}<span class="by">{t.root.author}</span>{/if}</span>
              {#if t.root.contents}<span class="contents">{t.root.contents}</span>{/if}
              {#if when(t.root)}<span class="date">{when(t.root)}</span>{/if}
            </span>
          </button>
          {#each t.replies as r (r.a.index)}
            <div class="reply" style:margin-left="{Math.min(r.depth, 3) * 14 + 4}px">
              <span class="head"><span class="by">{r.a.author ?? "Reply"}</span><span class="date">{when(r.a)}</span></span>
              <span class="body">{r.a.contents}</span>
              <span class="actions">
                <button class="link" onclick={() => startReply(t, r.a)}>Reply</button>
                <button class="link" onclick={() => editor.remove(t.page, r.a.index)}>Delete</button>
              </span>
            </div>
          {/each}
          {#if replying?.page === t.page && (replying.index === t.root.index || t.replies.some((r) => r.a.index === replying?.index))}
            <div class="compose">
              <!-- svelte-ignore a11y_autofocus -->
              <textarea
                bind:value={draft}
                autofocus
                rows="2"
                aria-label="Reply"
                placeholder="Write a reply"
                onkeydown={(e) => {
                  if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void sendReply();
                  else if (e.key === "Escape") replying = null;
                }}
              ></textarea>
              <span class="actions">
                <button onclick={() => (replying = null)}>Cancel</button>
                <button class="primary" disabled={!draft.trim() || editor.busy} onclick={sendReply}>Reply</button>
              </span>
            </div>
          {:else}
            <button class="link add-reply" onclick={() => startReply(t, t.root)}>Reply</button>
          {/if}
        </div>
      {/each}
    {/if}
  </div>
</div>

<style>
  .panel {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .bar {
    display: flex;
    gap: 4px;
    padding: 6px 8px 2px;
  }
  .bar select {
    flex: 1;
    min-width: 0;
  }
  .me {
    display: flex;
    gap: 6px;
    align-items: center;
    padding: 4px 10px;
    font-size: 12px;
    color: var(--muted);
  }
  .me input {
    flex: 1;
    padding: 2px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
  }
  .notice {
    margin: 0;
    padding: 2px 10px;
    font-size: 12px;
    color: var(--muted);
  }
  .list {
    flex: 1;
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
  .thread {
    padding-bottom: 4px;
    border-bottom: 1px solid var(--line);
    margin-bottom: 4px;
  }
  .item {
    width: 100%;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 5px 6px;
    text-align: left;
  }
  .item.selected {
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
  .text,
  .reply {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .head {
    display: flex;
    gap: 6px;
    align-items: baseline;
  }
  .by {
    font-weight: 600;
    font-size: 12px;
  }
  .kind + .by {
    font-weight: 400;
    color: var(--muted);
  }
  .contents,
  .body {
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .contents {
    color: var(--muted);
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
  }
  .date {
    font-size: 11px;
    color: var(--muted);
  }
  .reply {
    padding: 4px 6px;
    border-left: 2px solid var(--line);
  }
  .actions {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
  }
  .link {
    padding: 0;
    background: none;
    color: var(--accent);
    font-size: 12px;
  }
  .add-reply {
    margin-left: 24px;
  }
  .compose {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 4px 6px 4px 24px;
  }
  .compose textarea {
    resize: vertical;
    padding: 4px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
    font: inherit;
    font-size: 12px;
  }
  .empty {
    color: var(--muted);
    padding: 8px;
    margin: 0;
  }
</style>
