<script lang="ts">
  import { PREVIEW_SCALE, pageImageUrl } from "../lib/api";
  import { viewer } from "../lib/viewer.svelte";
  import { reading } from "../lib/reading.svelte";
  import { t } from "../lib/i18n.svelte";
  import TileGrid from "./TileGrid.svelte";
  import TextLayer from "./TextLayer.svelte";
  import SearchLayer from "./SearchLayer.svelte";
  import ReadAloudLayer from "./ReadAloudLayer.svelte";
  import CropLayer from "./CropLayer.svelte";
  import MeasureLayer from "./MeasureLayer.svelte";
  import CompareMarks from "./CompareMarks.svelte";
  import { compare } from "../lib/compare.svelte";
  import AnnotLayer from "./AnnotLayer.svelte";
  import FormLayer from "./FormLayer.svelte";
  import ContentLayer from "./ContentLayer.svelte";
  import LinkLayer from "./LinkLayer.svelte";
  import FieldBuilderLayer from "./FieldBuilderLayer.svelte";

  let { index }: { index: number } = $props();

  const doc = $derived(viewer.doc!);
  const layout = $derived(viewer.layout);
  const shown = $derived(viewer.shown.has(index));
  const tiled = $derived(viewer.isTiled(index));

  const previewUrl = $derived(
    pageImageUrl({ doc: doc.id, page: index, rev: viewer.pageRev(index), scale: PREVIEW_SCALE, preview: true, colors: reading.colors }),
  );

  // The sharp image. A new one loads hidden and replaces the old one only once
  // it has arrived, so zooming never flashes back to the blurry preview.
  const sharpScale = $derived(viewer.renderScale);
  const wantSharp = $derived(
    shown && !tiled && sharpScale > PREVIEW_SCALE * 1.05
      ? pageImageUrl({ doc: doc.id, page: index, rev: viewer.pageRev(index), scale: sharpScale, colors: reading.colors })
      : null,
  );
  let displayed = $state<string | null>(null);
  let pending = $state<string | null>(null);
  let retries = 0;

  $effect(() => {
    if (wantSharp === null) {
      pending = null;
      if (tiled) displayed = null;
    } else if (wantSharp !== displayed) {
      pending = wantSharp;
      retries = 0;
    }
  });

  function onSharpLoad() {
    displayed = pending;
    pending = null;
  }

  function onSharpError() {
    // Usually a render cancelled while the page scrolled past; try once more
    // if it is still on screen.
    const url = wantSharp;
    if (!url || retries >= 2) return;
    retries += 1;
    setTimeout(() => {
      if (wantSharp === url) pending = `${url}&retry=${retries}`;
    }, 250);
  }
</script>

<div
  class="page"
  style:left="{layout.lefts[index]}px"
  style:top="{layout.tops[index]}px"
  style:width="{layout.widths[index]}px"
  style:height="{layout.heights[index]}px"
  data-page={index + 1}
  role="group"
  aria-label={t("Page {n}", { n: index + 1 })}
>
  {#if shown}
    <img class="layer" src={previewUrl} alt="" draggable="false" />
    {#if tiled}
      <TileGrid {index} />
    {:else}
      {#if displayed}
        <img class="layer" src={displayed} alt="" draggable="false" />
      {/if}
      {#if pending}
        <img class="layer pending" src={pending} alt="" draggable="false" onload={onSharpLoad} onerror={onSharpError} />
      {/if}
    {/if}
    <SearchLayer {index} />
    <ReadAloudLayer {index} />
    {#if compare.shown}<CompareMarks side="old" page={index} scale={viewer.layout.scale} />{/if}
    <TextLayer {index} />
    <FormLayer {index} />
    <LinkLayer {index} />
    <FieldBuilderLayer {index} />
    <ContentLayer {index} />
    <AnnotLayer {index} />
    <CropLayer {index} />
    <MeasureLayer {index} />
  {/if}
</div>

<style>
  .page {
    position: absolute;
    background: var(--page-bg, #fff);
    box-shadow:
      0 0 0 1px var(--page-edge),
      0 1px 3px rgba(0, 0, 0, 0.08);
    overflow: hidden;
  }
  .layer {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    user-select: none;
    -webkit-user-select: none;
  }
  .pending {
    opacity: 0;
  }
</style>
