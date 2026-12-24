<script lang="ts">
  // Measure on one page: click points, see the line and its length as you
  // go. A distance (or a known length) ends at the second click; a path or
  // an area ends with a double-click or Enter. Shift keeps lines level,
  // upright or at 45°.
  import type { Point } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { fromView, pointToView } from "../lib/geometry";
  import { measure } from "../lib/measure.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { t } from "../lib/i18n.svelte";

  let { index }: { index: number } = $props();
  let layer = $state<HTMLDivElement>();

  const g = $derived(editor.annots.get(index)?.geometry ?? null);
  const scale = $derived(viewer.layout.scale);

  function local(e: PointerEvent | MouseEvent): Point | null {
    if (!layer || !g) return null;
    const r = layer.getBoundingClientRect();
    return fromView(g, (e.clientX - r.left) / scale, (e.clientY - r.top) / scale);
  }

  /** With Shift, the point turned to the nearest 45° from the last one. */
  function snapped(p: Point, shift: boolean): Point {
    const last = measure.page === index ? measure.points[measure.points.length - 1] : undefined;
    if (!shift || !last) return p;
    const dx = p.x - last.x;
    const dy = p.y - last.y;
    const len = Math.hypot(dx, dy);
    const a = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
    return { x: last.x + Math.cos(a) * len, y: last.y + Math.sin(a) * len };
  }

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const p = local(e);
    if (!p) return;
    // The second click of a double-click finishes a path or area.
    if (e.detail >= 2 && measure.page === index && measure.ready && measure.tool !== "distance" && measure.tool !== "calibrate") {
      void measure.finish();
      return;
    }
    measure.click(index, snapped(p, e.shiftKey));
  }

  function move(e: PointerEvent) {
    const p = local(e);
    if (p && measure.page === index) measure.hover = snapped(p, e.shiftKey);
  }

  const view = (p: Point) => {
    const v = pointToView(g!, p);
    return { x: v.x * scale, y: v.y * scale };
  };
  const drawn = $derived.by(() => {
    if (!g || measure.page !== index) return null;
    const pts = measure.hover && measure.calibrating === null ? [...measure.points, measure.hover] : measure.points;
    return pts.map(view);
  });
  const readout = $derived(measure.page === index ? measure.live(index) : null);
  const last = $derived(drawn && drawn.length ? drawn[drawn.length - 1] : null);
</script>

{#if measure.active && g}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="measure"
    bind:this={layer}
    onpointerdown={down}
    onpointermove={move}
    onpointerleave={() => measure.page === index && (measure.hover = null)}
    aria-label={t("Measuring area")}
  >
    {#if drawn && drawn.length}
      <svg class="lines" aria-hidden="true">
        {#if measure.tool === "area" && drawn.length >= 3}
          <polygon points={drawn.map((p) => `${p.x},${p.y}`).join(" ")} />
        {:else}
          <polyline points={drawn.map((p) => `${p.x},${p.y}`).join(" ")} />
        {/if}
        {#each drawn as p, i (i)}<circle cx={p.x} cy={p.y} r="3" />{/each}
      </svg>
      {#if readout && last}
        <span class="readout" role="status" style:left="{last.x + 12}px" style:top="{last.y - 26}px">{readout}</span>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .measure {
    position: absolute;
    inset: 0;
    z-index: 5;
    cursor: crosshair;
    touch-action: none;
  }
  .lines {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
    pointer-events: none;
  }
  polyline,
  polygon {
    fill: none;
    stroke: #e5484d;
    stroke-width: 1.5;
    stroke-dasharray: 5 3;
  }
  polygon {
    fill: rgba(229, 72, 77, 0.15);
  }
  circle {
    fill: #fff;
    stroke: #e5484d;
    stroke-width: 1.5;
  }
  .readout {
    position: absolute;
    padding: 2px 6px;
    border-radius: 4px;
    background: rgba(20, 20, 20, 0.85);
    color: #fff;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    pointer-events: none;
  }
</style>
