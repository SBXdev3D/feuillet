<script lang="ts">
  import { onMount } from "svelte";
  import { PREVIEW_SCALE, pageImageUrl } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { modKey } from "../lib/format";
  import { pages } from "../lib/pages.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { reading } from "../lib/reading.svelte";
  import { t } from "../lib/i18n.svelte";

  const THUMB_WIDTH = 116;

  const doc = $derived(viewer.doc!);
  let list: HTMLDivElement;
  const visible = new Set<number>();
  let flush = 0;
  let observer: IntersectionObserver | null = null;

  // Thumbnails reuse the low-resolution preview images, so they cost nothing
  // extra for pages the viewer has already shown.
  function url(page: number) {
    return pageImageUrl({ doc: doc.id, page, rev: viewer.pageRev(page), scale: PREVIEW_SCALE, preview: true, colors: reading.colors });
  }

  function size(page: number) {
    const p = doc.pages[page]!;
    const w = p.width >= p.height ? THUMB_WIDTH : Math.round((THUMB_WIDTH * p.width) / p.height);
    return { w, h: Math.round((w * p.height) / p.width) };
  }

  onMount(() => {
    observer = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          const page = Number((e.target as HTMLElement).dataset.index);
          if (e.isIntersecting) visible.add(page);
          else visible.delete(page);
        }
        cancelAnimationFrame(flush);
        flush = requestAnimationFrame(() => void viewer.setShown(null, [...visible]));
      },
      { root: list, rootMargin: "300px 0px" },
    );
    for (const el of list.querySelectorAll<HTMLElement>("[data-index]")) observer.observe(el);
    return () => {
      observer?.disconnect();
      observer = null;
      cancelAnimationFrame(flush);
      void viewer.setShown(null, []);
    };
  });

  /** Watches each thumbnail; page operations add and remove them. */
  function observe(el: HTMLElement) {
    observer?.observe(el);
    return {
      destroy() {
        observer?.unobserve(el);
        visible.delete(Number(el.dataset.index));
      },
    };
  }

  // Keep the current page's thumbnail in view while reading.
  $effect(() => {
    const el = list?.querySelector<HTMLElement>(`[data-index="${viewer.currentPage}"]`);
    el?.scrollIntoView({ block: "nearest" });
  });

  // ---- Reordering by dragging ---------------------------------------------------
  // Pointer events rather than HTML drag and drop, which the native file-drop
  // handler takes over on some platforms.

  let press: { page: number; x: number; y: number; id: number } | null = null;
  let dragging = $state<number[] | null>(null);
  /** Insertion point while dragging: the page the dropped pages go before. */
  let dropAt = $state<number | null>(null);
  let justDragged = false;

  function onPointerDown(e: PointerEvent, page: number) {
    if (e.button !== 0 || editor.busy) return;
    press = { page, x: e.clientX, y: e.clientY, id: e.pointerId };
  }

  function onPointerMove(e: PointerEvent) {
    if (!press || e.pointerId !== press.id) return;
    if (!dragging) {
      if (Math.hypot(e.clientX - press.x, e.clientY - press.y) < 6) return;
      const page = press.page;
      if (!pages.selected.has(page)) {
        pages.selected.clear();
        pages.selected.add(page);
        pages.anchor = page;
      }
      dragging = [...pages.selected].sort((a, b) => a - b);
      try {
        list.setPointerCapture(e.pointerId);
      } catch {
        // Already released; the drag still tracks moves over the list.
      }
    }
    const el = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-index]");
    if (el && list.contains(el)) {
      const r = el.getBoundingClientRect();
      const page = Number(el.dataset.index);
      dropAt = e.clientY < r.top + r.height / 2 ? page : page + 1;
    } else {
      const r = list.getBoundingClientRect();
      if (e.clientY > r.bottom - 24) dropAt = doc.pageCount;
      else if (e.clientY < r.top + 24) dropAt = 0;
    }
    // Scroll while dragging near the edges.
    const r = list.getBoundingClientRect();
    if (e.clientY < r.top + 30) list.scrollTop -= 12;
    else if (e.clientY > r.bottom - 30) list.scrollTop += 12;
  }

  function onPointerUp(e: PointerEvent) {
    if (!press || e.pointerId !== press.id) return;
    if (dragging && dropAt !== null) {
      void pages.move(dropAt, dragging);
      justDragged = true;
      setTimeout(() => (justDragged = false), 0);
    }
    press = null;
    dragging = null;
    dropAt = null;
  }

  function onClick(e: MouseEvent, page: number) {
    if (justDragged) return;
    pages.click(page, e);
  }

  function onKeydown(e: KeyboardEvent) {
    const mod = e.metaKey || e.ctrlKey;
    if ((e.key === "Delete" || e.key === "Backspace") && !mod && pages.selected.size) {
      e.preventDefault();
      e.stopPropagation();
      void pages.remove();
    } else if (mod && e.key.toLowerCase() === "a") {
      e.preventDefault();
      e.stopPropagation();
      pages.selectAll();
    } else if (e.key === "Escape" && pages.selected.size) {
      e.stopPropagation();
      pages.selected.clear();
    }
  }

  const count = $derived(pages.selected.size);
</script>

<div class="panel">
  <div class="actions" role="toolbar" aria-label={t("Page actions")}>
    <button class="icon" title={count > 1 ? t("Rotate {n} pages left", { n: count }) : t("Rotate page left")} aria-label={t("Rotate left")} disabled={editor.busy} onclick={() => pages.rotate(-90)}>
      <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
        <path d="M3.5 6.5A5 5 0 1 1 4 11" /><path d="M3.5 3v3.5H7" />
      </svg>
    </button>
    <button class="icon" title={count > 1 ? t("Rotate {n} pages right", { n: count }) : t("Rotate page right")} aria-label={t("Rotate right")} disabled={editor.busy} onclick={() => pages.rotate(90)}>
      <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
        <path d="M12.5 6.5A5 5 0 1 0 12 11" /><path d="M12.5 3v3.5H9" />
      </svg>
    </button>
    <button class="icon" title={count > 1 ? t("Insert a blank page after the {n} pages", { n: count }) : t("Insert a blank page after the page")} aria-label={t("Insert blank page")} disabled={editor.busy} onclick={() => pages.insertBlank()}>
      <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
        <path d="M4 1.5h5.5l3 3v10H4z" /><path d="M8.25 7v5M5.75 9.5h5" />
      </svg>
    </button>
    <button class="icon" title={t("Insert pages from a PDF…")} aria-label={t("Insert pages from a PDF")} disabled={editor.busy} onclick={() => pages.merge()}>
      <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
        <path d="M2.5 3.5h4v9h-4zM9.5 3.5h4v9h-4z" /><path d="M6.5 8h3M8.25 6.5 9.75 8l-1.5 1.5" />
      </svg>
    </button>
    <button class="icon" title={count > 1 ? t("Save the {n} pages as a new PDF…", { n: count }) : t("Save the page as a new PDF…")} aria-label={t("Extract pages")} disabled={editor.busy} onclick={() => pages.extract()}>
      <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
        <path d="M9.5 14.5H3.5v-13h5l3 3V8" /><path d="M10 12h4.5M12.75 10.25 14.5 12l-1.75 1.75" />
      </svg>
    </button>
    <button class="icon danger" title={count > 1 ? t("Delete the {n} pages", { n: count }) : t("Delete the page")} aria-label={t("Delete pages")} disabled={editor.busy || doc.pageCount < 2} onclick={() => pages.remove()}>
      <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
        <path d="M2.5 4.5h11M6 4.5v-2h4v2M4 4.5l.7 9.5h6.6l.7-9.5" />
      </svg>
    </button>
  </div>

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="thumbs"
    class:dragging={dragging !== null}
    bind:this={list}
    onkeydown={onKeydown}
    onpointermove={onPointerMove}
    onpointerup={onPointerUp}
    onpointercancel={onPointerUp}
  >
    {#each doc.pages as _, i (i)}
      {@const s = size(i)}
      {#if dropAt === i}<div class="drop-line" aria-hidden="true"></div>{/if}
      <button
        class="thumb"
        class:current={i === viewer.currentPage}
        class:picked={pages.selected.has(i)}
        class:lifted={dragging?.includes(i)}
        data-index={i}
        use:observe
        onpointerdown={(e) => onPointerDown(e, i)}
        onclick={(e) => onClick(e, i)}
        aria-label={t("Page {n}", { n: i + 1 })}
        aria-current={i === viewer.currentPage ? "page" : undefined}
        aria-pressed={pages.selected.has(i)}
      >
        <span class="frame" style:width="{s.w}px" style:height="{s.h}px">
          {#if viewer.thumbsShown.has(i)}
            <img src={url(i)} alt="" draggable="false" loading="lazy" />
          {/if}
        </span>
        <span class="num">{i + 1}</span>
      </button>
    {/each}
    {#if dropAt === doc.pageCount}<div class="drop-line" aria-hidden="true"></div>{/if}
    <p class="hint">{t("Drag to reorder. {mod}-click or Shift-click to pick several.", { mod: modKey })}</p>
  </div>
</div>

<style>
  .panel {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .actions {
    display: flex;
    justify-content: center;
    gap: 2px;
    padding: 4px 6px;
    border-bottom: 1px solid var(--line);
    flex: none;
  }
  .actions .icon {
    padding: 4px 5px;
  }
  .actions .danger:hover:not(:disabled) {
    color: #c62828;
  }
  .thumbs {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 10px 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }
  .thumb {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 6px;
    border: none;
    border-radius: 6px;
  }
  .thumb:hover:not(:disabled) {
    background: none;
  }
  .thumb.picked {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .thumb.picked:hover:not(:disabled) {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .thumbs.dragging {
    cursor: grabbing;
    user-select: none;
  }
  .thumb.lifted {
    opacity: 0.45;
  }
  .frame {
    display: block;
    background: var(--page-bg, #fff);
    box-shadow: 0 0 0 1px var(--page-edge);
    border-radius: 1px;
    overflow: hidden;
  }
  .frame img {
    width: 100%;
    height: 100%;
    display: block;
  }
  .thumb:hover .frame {
    box-shadow: 0 0 0 1px var(--muted);
  }
  .thumb.current .frame {
    box-shadow: 0 0 0 2px var(--accent);
  }
  .num {
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .thumb.current .num {
    color: var(--accent);
    font-weight: 600;
  }
  .drop-line {
    width: 120px;
    height: 3px;
    margin: -4px 0;
    border-radius: 2px;
    background: var(--accent);
    flex: none;
  }
  .hint {
    margin: 8px 12px 0;
    font-size: 11px;
    color: var(--muted);
    text-align: center;
  }
</style>
