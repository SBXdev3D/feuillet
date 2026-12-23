<script lang="ts">
  import { TILE_SIZE, pageImageUrl } from "../lib/api";
  import { viewer } from "../lib/viewer.svelte";
  import { reading } from "../lib/reading.svelte";

  let { index }: { index: number } = $props();

  const doc = $derived(viewer.doc!);
  const page = $derived(doc.pages[index]!);
  const layout = $derived(viewer.layout);
  const scale = $derived(viewer.renderScale);

  // Device-pixel size of the whole page at the render scale; must round like the core.
  const pageW = $derived(Math.max(1, Math.round(page.width * scale)));
  const pageH = $derived(Math.max(1, Math.round(page.height * scale)));
  // CSS px per device px of a tile. Differs from 1/dpr while a zoom settles.
  const cssPerPx = $derived(layout.widths[index]! / pageW);

  /** Tiles overlapping the viewport, plus one tile of margin. */
  const tiles = $derived.by(() => {
    const v = viewer.viewport;
    const tileCss = TILE_SIZE * cssPerPx;
    const x0 = v.left - layout.lefts[index]! - tileCss;
    const y0 = v.top - layout.tops[index]! - tileCss;
    const x1 = x0 + v.width + 2 * tileCss;
    const y1 = y0 + v.height + 2 * tileCss;
    const cols = Math.ceil(pageW / TILE_SIZE);
    const rows = Math.ceil(pageH / TILE_SIZE);
    const c0 = Math.max(0, Math.floor(x0 / tileCss));
    const c1 = Math.min(cols - 1, Math.floor(x1 / tileCss));
    const r0 = Math.max(0, Math.floor(y0 / tileCss));
    const r1 = Math.min(rows - 1, Math.floor(y1 / tileCss));
    const out: { key: string; url: string; left: number; top: number; width: number; height: number }[] = [];
    for (let y = r0; y <= r1; y++) {
      for (let x = c0; x <= c1; x++) {
        const w = Math.min(TILE_SIZE, pageW - x * TILE_SIZE);
        const h = Math.min(TILE_SIZE, pageH - y * TILE_SIZE);
        out.push({
          key: `${scale}:${x}:${y}`,
          url: pageImageUrl({ doc: doc.id, page: index, rev: viewer.pageRev(index), scale, tile: { x, y }, colors: reading.colors }),
          left: x * TILE_SIZE * cssPerPx,
          top: y * TILE_SIZE * cssPerPx,
          width: w * cssPerPx,
          height: h * cssPerPx,
        });
      }
    }
    return out;
  });
</script>

{#each tiles as t (t.key)}
  <img
    class="tile"
    src={t.url}
    alt=""
    draggable="false"
    style:left="{t.left}px"
    style:top="{t.top}px"
    style:width="{t.width}px"
    style:height="{t.height}px"
  />
{/each}

<style>
  .tile {
    position: absolute;
    user-select: none;
    -webkit-user-select: none;
  }
</style>
