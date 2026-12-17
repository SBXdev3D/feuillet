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

  // Areas proposed by Find and Redact.
  const proposed = $derived.by(() => {
    const marks = viewer.redactMarks;
    const geometry = marks?.pages[String(index)];
    if (!marks || !geometry) return [];
    const out: { key: string; x: number; y: number; w: number; h: number; on: boolean; current: boolean }[] = [];
    marks.items.forEach((item, i) => {
      if (item.page !== index) return;
      item.rects.forEach((rect, j) => {
        const r = toView(geometry, rect);
        out.push({ key: `r${i}:${j}`, x: r.x, y: r.y, w: r.width, h: r.height, on: item.on, current: i === marks.current });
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

{#each proposed as m (m.key)}
  <div
    class="proposed"
    class:off={!m.on}
    class:current={m.current}
    style:left="{m.x * scale - 2}px"
    style:top="{m.y * scale - 2}px"
    style:width="{m.w * scale + 4}px"
    style:height="{m.h * scale + 4}px"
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
  .proposed {
    position: absolute;
    border: 1.5px solid #e5484d;
    background: rgba(229, 72, 77, 0.18);
    border-radius: 2px;
    pointer-events: none;
  }
  .proposed.off {
    border-style: dashed;
    border-color: rgba(120, 120, 120, 0.7);
    background: none;
  }
  .proposed.current {
    box-shadow: 0 0 0 3px rgba(229, 72, 77, 0.35);
  }
  .mark.current {
    background: rgba(255, 140, 0, 0.6);
    box-shadow: 0 0 0 1px rgba(230, 110, 0, 0.9);
  }
</style>
