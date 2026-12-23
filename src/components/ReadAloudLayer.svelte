<script lang="ts">
  // The word being read on this page, and clicks that move reading to a word
  // while the Read Aloud bar is open.
  import { speech } from "../lib/speech.svelte";
  import { editor } from "../lib/editor.svelte";
  import { viewer } from "../lib/viewer.svelte";

  let { index }: { index: number } = $props();
  let mark = $state<HTMLElement>();

  const rect = $derived(speech.spot?.page === index ? speech.rect : null);
  const scale = $derived(viewer.layout.scale);

  $effect(() => {
    const page = mark?.parentElement;
    if (!page || !speech.active) return;
    const onClick = (e: MouseEvent) => {
      if (e.button !== 0 || editor.tool !== "select") return;
      if ((e.target as HTMLElement).closest("a, button, input, select, textarea, [role='button'], [role='link']")) return;
      const sel = window.getSelection();
      if (sel && !sel.isCollapsed) return;
      const box = page.getBoundingClientRect();
      void speech.readAt(index, (e.clientX - box.left) / scale, (e.clientY - box.top) / scale);
    };
    page.addEventListener("click", onClick);
    return () => page.removeEventListener("click", onClick);
  });
</script>

<div class="anchor" bind:this={mark} aria-hidden="true">
  {#if rect}
    <div
      class="word"
      style:left="{rect.x * scale - 2}px"
      style:top="{rect.y * scale - 2}px"
      style:width="{rect.width * scale + 4}px"
      style:height="{rect.height * scale + 4}px"
    ></div>
  {/if}
</div>

<style>
  .anchor {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .word {
    position: absolute;
    border-radius: 3px;
    background: rgba(255, 196, 0, 0.38);
    outline: 1.5px solid rgba(230, 160, 0, 0.9);
    mix-blend-mode: multiply;
    transition:
      left 0.08s,
      top 0.08s,
      width 0.08s;
  }
  :global(:root.high-contrast) .word {
    background: none;
    outline: 2px solid Highlight;
  }
</style>
