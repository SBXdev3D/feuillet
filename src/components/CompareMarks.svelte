<script lang="ts">
  // The changes found by Compare on one page of one side, drawn over it.
  import { compare, tone } from "../lib/compare.svelte";

  let { side, page, scale }: { side: "old" | "new"; page: number; scale: number } = $props();

  const marks = $derived.by(() => {
    const result = compare.result;
    if (!result) return [];
    const out: { key: string; x: number; y: number; w: number; h: number; tone: string; current: boolean; whole: boolean }[] = [];
    result.changes.forEach((c, i) => {
      const s = side === "old" ? c.old : c.new;
      s?.areas.forEach((a, j) => {
        if (a.page !== page) return;
        const r = a.rect;
        out.push({
          key: `${i}:${j}`,
          x: r.x,
          y: r.y,
          w: r.width,
          h: r.height,
          tone: tone(c.kind, side),
          current: i === compare.index,
          whole: c.kind === "pageAdded" || c.kind === "pageRemoved",
        });
      });
    });
    return out;
  });
</script>

{#each marks as m (m.key)}
  <div
    class="change {m.tone}"
    class:current={m.current}
    class:whole={m.whole}
    style:left="{m.x * scale - 2}px"
    style:top="{m.y * scale - 2}px"
    style:width="{m.w * scale + 4}px"
    style:height="{m.h * scale + 4}px"
  ></div>
{/each}

<style>
  .change {
    position: absolute;
    pointer-events: none;
    border-radius: 2px;
    mix-blend-mode: multiply;
  }
  .removed {
    background: rgba(230, 60, 60, 0.28);
  }
  .added {
    background: rgba(40, 170, 90, 0.28);
  }
  .looks {
    background: rgba(240, 160, 20, 0.16);
    outline: 1.5px dashed rgba(220, 130, 0, 0.9);
  }
  .whole {
    background: transparent;
    outline-width: 4px;
    outline-style: solid;
    outline-offset: -4px;
  }
  .removed.whole {
    outline-color: rgba(230, 60, 60, 0.7);
  }
  .added.whole {
    outline-color: rgba(40, 170, 90, 0.7);
  }
  .current {
    box-shadow: 0 0 0 2px var(--accent);
  }
</style>
