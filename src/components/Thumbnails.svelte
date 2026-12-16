<script lang="ts">
  import { onMount } from "svelte";
  import { PREVIEW_SCALE, pageImageUrl } from "../lib/api";
  import { viewer } from "../lib/viewer.svelte";

  const THUMB_WIDTH = 116;

  const doc = $derived(viewer.doc!);
  let list: HTMLDivElement;
  const visible = new Set<number>();
  let flush = 0;

  // Thumbnails reuse the low-resolution preview images, so they cost nothing
  // extra for pages the viewer has already shown.
  function url(page: number) {
    return pageImageUrl({ doc: doc.id, page, rev: viewer.pageRev(page), scale: PREVIEW_SCALE, preview: true });
  }

  function size(page: number) {
    const p = doc.pages[page]!;
    const w = p.width >= p.height ? THUMB_WIDTH : Math.round((THUMB_WIDTH * p.width) / p.height);
    return { w, h: Math.round((w * p.height) / p.width) };
  }

  onMount(() => {
    const observer = new IntersectionObserver(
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
      observer.disconnect();
      cancelAnimationFrame(flush);
      void viewer.setShown(null, []);
    };
  });

  // Keep the current page's thumbnail in view while reading.
  $effect(() => {
    const el = list?.querySelector<HTMLElement>(`[data-index="${viewer.currentPage}"]`);
    el?.scrollIntoView({ block: "nearest" });
  });
</script>

<div class="thumbs" bind:this={list}>
  {#each doc.pages as _, i (i)}
    {@const s = size(i)}
    <button
      class="thumb"
      class:current={i === viewer.currentPage}
      data-index={i}
      onclick={() => viewer.goToPage(i)}
      aria-label="Page {i + 1}"
      aria-current={i === viewer.currentPage ? "page" : undefined}
    >
      <span class="frame" style:width="{s.w}px" style:height="{s.h}px">
        {#if viewer.thumbsShown.has(i)}
          <img src={url(i)} alt="" draggable="false" loading="lazy" />
        {/if}
      </span>
      <span class="num">{i + 1}</span>
    </button>
  {/each}
</div>

<style>
  .thumbs {
    height: 100%;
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
  }
  .thumb:hover:not(:disabled) {
    background: none;
  }
  .frame {
    display: block;
    background: #fff;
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
</style>
