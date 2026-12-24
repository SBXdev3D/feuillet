<script lang="ts">
  // The crop box on the page being cropped: drag inside to move it, drag a
  // handle to resize it, drag outside to draw a new one. Arrow keys move it
  // (Shift: 10 points); with Alt they move its right or bottom edge.
  import { MIN_SIDE, crop } from "../lib/crop.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { t } from "../lib/i18n.svelte";

  let { index }: { index: number } = $props();

  const scale = $derived(viewer.layout.scale);
  const g = $derived(crop.geometry);
  const r = $derived(crop.rect);

  type Grip = "move" | "draw" | "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";
  const GRIPS: Grip[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];
  let drag: { grip: Grip; x: number; y: number; start: typeof r } | null = null;
  let layer = $state<HTMLElement>();

  function point(e: PointerEvent) {
    const box = layer!.getBoundingClientRect();
    return { x: (e.clientX - box.left) / scale, y: (e.clientY - box.top) / scale };
  }

  function down(e: PointerEvent, grip: Grip) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const p = point(e);
    drag = { grip, x: p.x, y: p.y, start: { ...r } };
    if (grip === "draw") crop.rect = { x: p.x, y: p.y, width: 0, height: 0 };
    try {
      layer!.setPointerCapture(e.pointerId);
    } catch {
      // A synthetic pointer (scripted runs) can't be captured.
    }
  }

  function move(e: PointerEvent) {
    if (!drag || !g) return;
    const p = point(e);
    const W = g.width;
    const H = g.height;
    const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
    const s = drag.start;
    let x0 = s.x;
    let y0 = s.y;
    let x1 = s.x + s.width;
    let y1 = s.y + s.height;
    const dx = p.x - drag.x;
    const dy = p.y - drag.y;
    if (drag.grip === "draw") {
      [x0, x1] = [Math.min(drag.x, p.x), Math.max(drag.x, p.x)];
      [y0, y1] = [Math.min(drag.y, p.y), Math.max(drag.y, p.y)];
      x0 = clamp(x0, 0, W);
      x1 = clamp(x1, 0, W);
      y0 = clamp(y0, 0, H);
      y1 = clamp(y1, 0, H);
    } else if (drag.grip === "move") {
      const mx = clamp(dx, -s.x, W - (s.x + s.width));
      const my = clamp(dy, -s.y, H - (s.y + s.height));
      x0 += mx;
      x1 += mx;
      y0 += my;
      y1 += my;
    } else {
      if (drag.grip.includes("w")) x0 = clamp(s.x + dx, 0, x1 - MIN_SIDE);
      if (drag.grip.includes("e")) x1 = clamp(x1 + dx, x0 + MIN_SIDE, W);
      if (drag.grip.includes("n")) y0 = clamp(s.y + dy, 0, y1 - MIN_SIDE);
      if (drag.grip.includes("s")) y1 = clamp(y1 + dy, y0 + MIN_SIDE, H);
    }
    crop.rect = { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
  }

  function up() {
    if (drag?.grip === "draw" && (r.width < MIN_SIDE || r.height < MIN_SIDE)) crop.rect = drag.start;
    drag = null;
  }

  function key(e: KeyboardEvent) {
    if (!g) return;
    const step = e.shiftKey ? 10 : 1;
    const d = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
    if (d) {
      e.preventDefault();
      const n = { ...r };
      if (e.altKey) {
        n.width = Math.min(g.width - n.x, Math.max(MIN_SIDE, n.width + d[0]!));
        n.height = Math.min(g.height - n.y, Math.max(MIN_SIDE, n.height + d[1]!));
      } else {
        n.x = Math.min(g.width - n.width, Math.max(0, n.x + d[0]!));
        n.y = Math.min(g.height - n.height, Math.max(0, n.y + d[1]!));
      }
      crop.rect = n;
    } else if (e.key === "Enter") {
      e.preventDefault();
      void crop.apply("box");
    } else if (e.key === "Escape") {
      e.preventDefault();
      crop.stop();
    }
  }
</script>

{#if crop.active && crop.page === index && g}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="crop" bind:this={layer} onpointerdown={(e) => down(e, "draw")} onpointermove={move} onpointerup={up} onpointercancel={up}>
    <div class="shade" style:clip-path="polygon(evenodd, 0 0, 100% 0, 100% 100%, 0 100%, 0 0, {r.x * scale}px {r.y * scale}px, {(r.x + r.width) * scale}px {r.y * scale}px, {(r.x + r.width) * scale}px {(r.y + r.height) * scale}px, {r.x * scale}px {(r.y + r.height) * scale}px, {r.x * scale}px {r.y * scale}px)"></div>
    <div
      class="box"
      role="slider"
      tabindex="0"
      aria-label={t("Crop box")}
      aria-valuetext={t("{w} by {h} points", { w: Math.round(r.width), h: Math.round(r.height) })}
      aria-valuenow={Math.round(r.width)}
      style:left="{r.x * scale}px"
      style:top="{r.y * scale}px"
      style:width="{r.width * scale}px"
      style:height="{r.height * scale}px"
      onpointerdown={(e) => down(e, "move")}
      onkeydown={key}
    >
      {#each GRIPS as grip (grip)}
        <span class="grip {grip}" onpointerdown={(e) => down(e, grip)}></span>
      {/each}
    </div>
  </div>
{/if}

<style>
  .crop {
    position: absolute;
    inset: 0;
    z-index: 5;
    cursor: crosshair;
    touch-action: none;
  }
  .shade {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.45);
    pointer-events: none;
  }
  .box {
    position: absolute;
    box-sizing: border-box;
    border: 1.5px solid var(--accent);
    outline: 1px dashed rgba(255, 255, 255, 0.9);
    outline-offset: -3px;
    cursor: move;
  }
  .box:focus-visible {
    box-shadow: 0 0 0 3px var(--accent-soft);
  }
  .grip {
    position: absolute;
    width: 10px;
    height: 10px;
    margin: -5px 0 0 -5px;
    background: #fff;
    border: 1.5px solid var(--accent);
    border-radius: 2px;
  }
  .nw {
    left: 0;
    top: 0;
    cursor: nwse-resize;
  }
  .n {
    left: 50%;
    top: 0;
    cursor: ns-resize;
  }
  .ne {
    left: 100%;
    top: 0;
    cursor: nesw-resize;
  }
  .e {
    left: 100%;
    top: 50%;
    cursor: ew-resize;
  }
  .se {
    left: 100%;
    top: 100%;
    cursor: nwse-resize;
  }
  .s {
    left: 50%;
    top: 100%;
    cursor: ns-resize;
  }
  .sw {
    left: 0;
    top: 100%;
    cursor: nesw-resize;
  }
  .w {
    left: 0;
    top: 50%;
    cursor: ew-resize;
  }
</style>
