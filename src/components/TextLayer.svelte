<script lang="ts">
  import { viewer } from "../lib/viewer.svelte";
  import { rotationTransform, toUnrotated, unrotatedSize } from "../lib/geometry";

  let { index }: { index: number } = $props();

  $effect(() => {
    void viewer.loadText(index);
  });

  const text = $derived(viewer.texts.get(index));
  const scale = $derived(viewer.layout.scale);

  let measureCtx: CanvasRenderingContext2D | null = null;
  function measure(s: string): number {
    measureCtx ??= document.createElement("canvas").getContext("2d");
    if (!measureCtx) return s.length * 50;
    measureCtx.font = "100px sans-serif";
    return measureCtx.measureText(s).width;
  }

  /** Runs laid out in unrotated page space, in points; zoom only multiplies. */
  const runs = $derived.by(() => {
    if (!text) return [];
    const g = text.geometry;
    return text.runs.map((run, i) => {
      const r = toUnrotated(g, run.rect);
      // Stretch the browser's font to the PDF's width so selection lines up.
      const natural = (measure(run.text) * r.height) / 100;
      const next = text.runs[i + 1];
      let after: "space" | "break" | "none" = "none";
      if (next) {
        const n = toUnrotated(g, next.rect);
        const sameLine = Math.abs(n.y - r.y) < Math.max(r.height, n.height) / 2;
        after = !sameLine ? "break" : /\s$/.test(run.text) || /^\s/.test(next.text) ? "none" : "space";
      }
      return { text: run.text, ...r, stretch: natural > 0 ? r.width / natural : 1, after };
    });
  });

  const size = $derived(text ? unrotatedSize(text.geometry) : { width: 0, height: 0 });
</script>

{#if text}
  <div
    class="text-layer"
    style:width="{size.width * scale}px"
    style:height="{size.height * scale}px"
    style:transform={rotationTransform(text.geometry, scale)}
  >
    {#each runs as run, i (i)}<span
        style:left="{run.x * scale}px"
        style:top="{run.y * scale}px"
        style:font-size="{run.height * scale}px"
        style:transform="scaleX({run.stretch})">{run.text}</span
      >{#if run.after !== "none"}<span class="sep">{run.after === "break" ? "\n" : " "}</span>{/if}{/each}
  </div>
{/if}

<style>
  .text-layer {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
    color: transparent;
    line-height: 1;
    font-family: sans-serif;
    white-space: pre;
    cursor: text;
    user-select: text;
    -webkit-user-select: text;
  }
  .text-layer > span {
    position: absolute;
    transform-origin: 0 0;
  }
  /* Separators exist only so copied text has spaces and line breaks; they
     must not paint a selection band across the top of the page. */
  .text-layer > span.sep {
    position: static;
  }
  .text-layer::selection,
  .text-layer ::selection {
    background: transparent;
    color: transparent;
  }
  .text-layer > span:not(.sep)::selection {
    background: var(--selection);
  }
</style>
