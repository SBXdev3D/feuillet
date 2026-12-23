<script lang="ts">
  // One page at a time, fitted to the screen on black. Keys are handled by
  // the app (presentation.key); a click moves on, and the pointer hides when
  // still.
  import { pageImageUrl } from "../lib/api";
  import { presentation } from "../lib/presentation.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { t } from "../lib/i18n.svelte";

  let width = $state(window.innerWidth);
  let height = $state(window.innerHeight);
  let idle = $state(false);
  let counter = $state(true);
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  let counterTimer: ReturnType<typeof setTimeout> | undefined;

  const doc = $derived(viewer.doc!);
  const count = $derived(doc.pageCount);

  /** Device pixels per point for `page` fitted to the screen. */
  function fit(page: number): { scale: number; w: number; h: number } {
    const size = doc.pages[page] ?? { width: 612, height: 792 };
    const s = Math.min(width / size.width, height / size.height);
    return { scale: Math.min(s * window.devicePixelRatio, 16), w: size.width * s, h: size.height * s };
  }

  function url(page: number): string {
    return pageImageUrl({ doc: doc.id, page, rev: viewer.pageRev(page), scale: Math.round(fit(page).scale * 100) / 100 });
  }

  const box = $derived(fit(presentation.page));
  const src = $derived(url(presentation.page));

  // The next and previous pages load ahead, so moving on is instant.
  $effect(() => {
    for (const p of [presentation.page + 1, presentation.page - 1]) {
      if (p >= 0 && p < count) new Image().src = url(p);
    }
  });

  // The page number shows for a moment after each move.
  $effect(() => {
    void presentation.page;
    counter = true;
    clearTimeout(counterTimer);
    counterTimer = setTimeout(() => (counter = false), 1500);
  });

  function moved() {
    idle = false;
    clearTimeout(idleTimer);
    idleTimer = setTimeout(() => (idle = true), 2000);
  }

  function click(event: MouseEvent) {
    if (event.button === 0) presentation.next();
  }
</script>

<svelte:window
  onresize={() => {
    width = window.innerWidth;
    height = window.innerHeight;
  }}
/>

<!-- Keys are handled for the whole window (presentation.key). -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<div
  class="presentation"
  class:idle
  onmousemove={moved}
  onclick={click}
  oncontextmenu={(e) => {
    e.preventDefault();
    presentation.previous();
  }}
  role="region"
  aria-label={t("Presentation")}
  aria-roledescription={t("Presentation")}
>
  {#if !presentation.blank}
    <img {src} alt={t("Page {n} of {count}", { n: presentation.page + 1, count })} style:width="{box.w}px" style:height="{box.h}px" draggable="false" />
  {/if}
  <div class="counter" class:shown={counter && !presentation.blank} aria-hidden="true">
    {presentation.page + 1} / {count}
  </div>
</div>

<style>
  .presentation {
    position: fixed;
    inset: 0;
    z-index: 1000;
    background: #000;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: default;
    user-select: none;
  }
  .presentation.idle {
    cursor: none;
  }
  img {
    display: block;
    background: #fff;
  }
  .counter {
    position: absolute;
    right: 16px;
    bottom: 12px;
    padding: 4px 10px;
    border-radius: 6px;
    background: rgb(0 0 0 / 60%);
    color: #fff;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    opacity: 0;
    transition: opacity 0.3s;
  }
  .counter.shown {
    opacity: 1;
  }
  @media (prefers-reduced-motion: reduce) {
    .counter {
      transition: none;
    }
  }
</style>
