<script lang="ts">
  import { onMount } from "svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { editor, isMarkupTool } from "../lib/editor.svelte";
  import Page from "./Page.svelte";
  import { t } from "../lib/i18n.svelte";

  let scroller: HTMLDivElement;
  let frame = 0;

  const near = $derived(viewer.doc ? viewer.pagesNearViewport() : []);

  // Tell the engine which pages to keep rendering; pages mount once it knows.
  $effect(() => {
    void viewer.setShown(near, null);
  });

  /** With a markup tool, selecting text marks it up as soon as the mouse is released. */
  function onPointerUp() {
    const tool = editor.tool;
    if (!isMarkupTool(tool)) return;
    // The selection settles after the event.
    setTimeout(() => {
      if (!window.getSelection()?.isCollapsed) editor.markupSelection(tool);
    }, 0);
  }

  function onScroll() {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      viewer.updateViewport();
    });
  }

  /** Ctrl/⌘ + wheel, and trackpad pinch (which arrives as ctrl + wheel), zoom at the pointer. */
  function onWheel(e: WheelEvent) {
    if (!e.ctrlKey && !e.metaKey) return;
    e.preventDefault();
    const rect = scroller.getBoundingClientRect();
    const delta = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY;
    const factor = Math.exp(-delta * 0.0025);
    viewer.setZoom(viewer.zoom * factor, { x: e.clientX - rect.left, y: e.clientY - rect.top });
  }

  function watchPixelRatio(): () => void {
    const query = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    const onChange = () => {
      viewer.dpr = window.devicePixelRatio || 1;
      stop = watchPixelRatio();
    };
    let stop = () => query.removeEventListener("change", onChange);
    query.addEventListener("change", onChange, { once: true });
    return () => stop();
  }

  onMount(() => {
    viewer.scroller = scroller;
    viewer.updateViewport();
    viewer.fit();
    void viewer.restoreView();
    scroller.focus({ preventScroll: true });

    const resize = new ResizeObserver(() => {
      viewer.updateViewport();
      viewer.fit();
    });
    resize.observe(scroller);
    scroller.addEventListener("wheel", onWheel, { passive: false });
    scroller.addEventListener("pointerup", onPointerUp);
    const stopDpr = watchPixelRatio();

    return () => {
      resize.disconnect();
      scroller.removeEventListener("wheel", onWheel);
      scroller.removeEventListener("pointerup", onPointerUp);
      stopDpr();
      cancelAnimationFrame(frame);
      viewer.scroller = null;
    };
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  class="scroller"
  bind:this={scroller}
  onscroll={onScroll}
  tabindex="0"
  aria-label={t("Document pages")}
>
  <div class="content" style:width="{viewer.layout.contentWidth}px" style:height="{viewer.layout.contentHeight}px">
    {#each near as index (index)}
      <Page {index} />
    {/each}
  </div>
</div>

<style>
  .scroller {
    flex: 1;
    overflow: auto;
    min-width: 0;
    outline: none;
    overscroll-behavior: contain;
  }
  .scroller:focus-visible {
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .content {
    position: relative;
  }
</style>
