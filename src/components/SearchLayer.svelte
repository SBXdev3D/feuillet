<script lang="ts">
  import { viewer } from "../lib/viewer.svelte";
  import { toView } from "../lib/geometry";

  let { index }: { index: number } = $props();

  const marks = $derived.by(() => {
    const results = viewer.search.results;
    const geometry = results?.pages[String(index)];
    if (!results || !geometry) return [];
    const current = viewer.search.index;
    const out: { key: string; x: number; y: number; w: number; h: number; current: boolean }[] = [];
    results.hits.forEach((hit, i) => {
      if (hit.page !== index) return;
      hit.rects.forEach((rect, j) => {
        const r = toView(geometry, rect);
        out.push({ key: `${i}:${j}`, x: r.x, y: r.y, w: r.width, h: r.height, current: i === current });
      });
    });
    return out;
  });

  const scale = $derived(viewer.layout.scale);
</script>

{#each marks as m (m.key)}
  <div
    class="mark"
    class:current={m.current}
    style:left="{m.x * scale - 1}px"
    style:top="{m.y * scale - 1}px"
    style:width="{m.w * scale + 2}px"
    style:height="{m.h * scale + 2}px"
  ></div>
{/each}

<style>
  .mark {
    position: absolute;
    border-radius: 2px;
    background: rgba(255, 200, 0, 0.38);
    mix-blend-mode: multiply;
    pointer-events: none;
  }
  .mark.current {
    background: rgba(255, 140, 0, 0.6);
    box-shadow: 0 0 0 1px rgba(230, 110, 0, 0.9);
  }
</style>
