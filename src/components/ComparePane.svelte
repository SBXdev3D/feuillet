<script lang="ts">
  // Another open document beside the active one, to read and compare. It
  // follows the active document's page when "In step" is on.
  import { onMount } from "svelte";
  import { pageImageUrl } from "../lib/api";
  import { session } from "../lib/stores.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { reading } from "../lib/reading.svelte";
  import { compare } from "../lib/compare.svelte";
  import { t } from "../lib/i18n.svelte";
  import CompareMarks from "./CompareMarks.svelte";

  const PAD = 12;
  const GAP = 10;

  const tab = $derived(session.tabs.find((t) => t.doc.id === session.beside) ?? null);
  const others = $derived(session.tabs.filter((t) => t.doc.id !== session.doc?.id));

  let scroller: HTMLDivElement;
  let width = $state(400);
  let dpr = $state(window.devicePixelRatio || 1);

  // Pages at the pane's width, top to bottom.
  const layout = $derived.by(() => {
    const pages = tab?.doc.pages ?? [];
    const w = Math.max(100, width - 2 * PAD);
    const widest = Math.max(1, ...pages.map((p) => p.width));
    let y = PAD;
    return pages.map((p) => {
      const scale = w / widest;
      const box = { top: y, width: Math.round(p.width * scale), height: Math.round(p.height * scale), scale };
      y += box.height + GAP;
      return box;
    });
  });
  const contentHeight = $derived(layout.length ? layout[layout.length - 1]!.top + layout[layout.length - 1]!.height + PAD : 0);

  // Which pages to draw: those near the visible part.
  let top = $state(0);
  let height = $state(600);
  const near = $derived(
    layout.map((b, i) => (b.top + b.height > top - height && b.top < top + 2 * height ? i : -1)).filter((i) => i >= 0),
  );
  const current = $derived.by(() => {
    let page = 0;
    for (let i = 0; i < layout.length; i++) if (layout[i]!.top <= top + height * 0.3) page = i;
    return page;
  });

  // In step: follow the active document's page.
  $effect(() => {
    if (!session.inStep || !scroller || !tab) return;
    const page = Math.min(viewer.currentPage, layout.length - 1);
    const box = layout[page];
    if (box && page !== current) scroller.scrollTop = box.top - PAD;
  });

  // Compare: show the selected change.
  $effect(() => {
    const focus = compare.besideFocus;
    if (!focus || !scroller || !compare.shown) return;
    const box = layout[focus.page];
    if (!box) return;
    const y = box.top + focus.y * box.scale;
    if (y < scroller.scrollTop + 8 || y > scroller.scrollTop + scroller.clientHeight - 24) scroller.scrollTop = y - scroller.clientHeight / 3;
  });

  onMount(() => {
    const observer = new ResizeObserver(() => {
      width = scroller.clientWidth;
      height = scroller.clientHeight;
    });
    observer.observe(scroller);
    return () => observer.disconnect();
  });
</script>

<section class="pane" aria-label={t("Side by side")}>
  <header>
    <select
      aria-label={t("Document beside")}
      value={session.beside}
      onchange={(e) => session.showBeside(Number(e.currentTarget.value))}
    >
      {#each others as other (other.doc.id)}<option value={other.doc.id}>{other.doc.fileName ?? t("Untitled")}</option>{/each}
    </select>
    <label title={t("Follow the page of the document on the left")}><input type="checkbox" bind:checked={session.inStep} /> {t("In step")}</label>
    <button title={t("Edit this one: swap the two documents")} onclick={() => session.swapBeside()}>{t("Swap")}</button>
    <button title={t("Find what changed from the document on the left to this one")} onclick={() => void compare.start()} disabled={compare.running}>{t("Compare")}</button>
    <button class="close" aria-label={t("Close side by side")} title={t("Close")} onclick={() => session.showBeside(null)}>
      <svg viewBox="0 0 16 16" width="10" height="10" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" /></svg>
    </button>
  </header>
  <div
    class="scroll"
    bind:this={scroller}
    onscroll={() => {
      top = scroller.scrollTop;
    }}
  >
    {#if tab}
      <div class="content" style:height="{contentHeight}px">
        {#each near as i (`${tab.doc.id}:${i}`)}
          {@const b = layout[i]!}
          <div class="page" style:top="{b.top}px" style:width="{b.width}px" style:height="{b.height}px" data-beside-page={i + 1}>
            <img
              alt={t("Page {n}", { n: i + 1 })}
              src={pageImageUrl({ doc: tab.doc.id, page: i, rev: tab.state?.rev ?? tab.doc.rev, scale: b.scale * dpr, colors: reading.colors })}
              draggable="false"
            />
            {#if compare.shown}<CompareMarks side="new" page={i} scale={b.scale} />{/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>
  <footer>{t("Page {n} of {count} · read only", { n: current + 1, count: layout.length })}</footer>
</section>

<svelte:window onresize={() => (dpr = window.devicePixelRatio || 1)} />

<style>
  .pane {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    border-left: 1px solid var(--line);
    background: var(--canvas);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
    font-size: 12px;
  }
  header select {
    flex: 1;
    min-width: 0;
  }
  header label {
    display: flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
  }
  .close {
    padding: 3px 6px;
  }
  .scroll {
    flex: 1;
    overflow: auto;
    position: relative;
  }
  .content {
    position: relative;
  }
  .page {
    position: absolute;
    left: 50%;
    transform: translateX(-50%);
    background: #fff;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.18);
  }
  .page img {
    display: block;
    width: 100%;
    height: 100%;
    user-select: none;
  }
  footer {
    padding: 3px 10px;
    font-size: 11px;
    color: var(--muted);
    border-top: 1px solid var(--line);
    background: var(--surface);
  }
</style>
