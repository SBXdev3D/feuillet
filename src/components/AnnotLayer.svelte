<script lang="ts">
  import type { Annotation, Point } from "../lib/api";
  import { editor, isDrawTool } from "../lib/editor.svelte";
  import { fromView, toView, viewRectToPdf } from "../lib/geometry";
  import { viewer } from "../lib/viewer.svelte";
  import TextPromptBox from "./TextPromptBox.svelte";
  import { tn } from "../lib/i18n.svelte";
  import { Nudge, announcer, arrowStep, describeAnnotation } from "../lib/a11y.svelte";

  let { index }: { index: number } = $props();

  let layer: HTMLDivElement;

  $effect(() => {
    void editor.load(index);
  });

  const listed = $derived(editor.annots.get(index));
  const scale = $derived(viewer.layout.scale);
  const tool = $derived(editor.tool);
  /** Tools that draw on the page take every pointer event over it. */
  const capturing = $derived(isDrawTool(tool) || tool === "note" || tool === "text" || tool === "sign" || tool === "stamp");

  const MARKUP = new Set(["highlight", "underline", "strikeOut", "squiggly"]);

  const boxes = $derived.by(() => {
    if (!listed) return [];
    // Replies live in the comments panel, not on the page.
    return listed.annotations.filter((a) => a.replyTo === null).map((a) => {
      const r = toView(listed.geometry, a.rect);
      return { a, x: r.x * scale, y: r.y * scale, w: r.width * scale, h: r.height * scale, markup: MARKUP.has(a.kind) };
    });
  });

  const isSelected = (a: Annotation) => editor.selected?.page === index && editor.selected.index === a.index;

  /** Keeps pointer events coming while the pointer leaves the element. */
  function capture(el: HTMLElement, pointerId: number) {
    try {
      el.setPointerCapture(pointerId);
    } catch {
      // The pointer is already gone (or synthetic); the gesture still works.
    }
  }

  /** Pointer position in page pixels. */
  function local(e: PointerEvent | MouseEvent) {
    const r = layer.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  function toPdf(p: { x: number; y: number }): Point | null {
    return listed ? fromView(listed.geometry, p.x / scale, p.y / scale) : null;
  }

  // ---- Moving annotations with the Select tool --------------------------------------

  let drag = $state<{ index: number; start: { x: number; y: number }; dx: number; dy: number } | null>(null);

  function startDrag(e: PointerEvent, a: Annotation) {
    if (tool !== "select" || e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    editor.selected = { page: index, index: a.index };
    editor.prompt = null;
    capture(e.currentTarget as HTMLElement, e.pointerId);
    drag = { index: a.index, start: local(e), dx: 0, dy: 0 };
  }

  function moveDrag(e: PointerEvent) {
    if (!drag) return;
    const p = local(e);
    drag.dx = p.x - drag.start.x;
    drag.dy = p.y - drag.start.y;
  }

  function endDrag(e: PointerEvent) {
    const d = drag;
    drag = null;
    if (!d || Math.hypot(d.dx, d.dy) < 3) return;
    const from = toPdf(d.start);
    const to = toPdf(local(e));
    if (from && to) void editor.update(index, d.index, { op: "move", dx: to.x - from.x, dy: to.y - from.y });
  }

  // ---- The keyboard: Tab to an annotation, Enter to edit its text, arrows to
  // move it (Shift: 10 points), Delete to remove it --------------------------------

  const nudge = new Nudge((key, dx, dy) => {
    if (!listed) return;
    const a = fromView(listed.geometry, 0, 0);
    const b = fromView(listed.geometry, dx, dy);
    refocus = key;
    void editor.update(index, key, { op: "move", dx: b.x - a.x, dy: b.y - a.y });
    announcer.say(tn(Math.round(Math.hypot(dx, dy)), "Moved {n} point", "Moved {n} points"));
  });

  // The list reloads after a move: keep the keyboard on the same annotation.
  let refocus = $state<number | null>(null);
  $effect(() => {
    void boxes;
    const want = refocus;
    if (want === null || !layer) return;
    const el = layer.querySelector<HTMLElement>(`[data-annot="${want}"]`);
    if (el && document.activeElement !== el && !editor.busy) {
      el.focus();
      refocus = null;
    }
  });

  function onBoxKey(e: KeyboardEvent, a: Annotation) {
    if (tool !== "select") return;
    const step = arrowStep(e);
    if (step && !e.altKey && !e.metaKey && !e.ctrlKey) {
      e.preventDefault();
      e.stopPropagation();
      editor.selected = { page: index, index: a.index };
      nudge.add(a.index, step.dx, step.dy);
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      nudge.flush();
      editText(a);
    }
  }

  function editText(a: Annotation) {
    if (tool === "select") editor.editText(index, a.index);
  }

  // Clicks that reach the page: select markup under the pointer, or clear the
  // selection. Text selection drags are left alone.
  $effect(() => {
    const page = layer.parentElement;
    if (!page) return;
    const onClick = (e: MouseEvent) => {
      if (editor.tool !== "select" || !window.getSelection()?.isCollapsed) return;
      const p = local(e);
      const hit = [...boxes].reverse().find((b) => b.markup && p.x >= b.x && p.x <= b.x + b.w && p.y >= b.y && p.y <= b.y + b.h);
      if (hit) editor.selected = { page: index, index: hit.a.index };
      else if (editor.selected?.page === index) editor.selected = null;
    };
    page.addEventListener("click", onClick);
    return () => page.removeEventListener("click", onClick);
  });

  // ---- Drawing with the Draw, Text and Note tools --------------------------------

  let stroke = $state<{ x: number; y: number }[] | null>(null);

  function startDraw(e: PointerEvent) {
    if (!capturing || e.button !== 0) return;
    e.preventDefault();
    capture(layer, e.pointerId);
    stroke = [local(e)];
  }

  function moveDraw(e: PointerEvent) {
    if (!stroke) return;
    const p = local(e);
    if (tool === "ink") {
      const last = stroke[stroke.length - 1]!;
      if (Math.hypot(p.x - last.x, p.y - last.y) >= 1.5) stroke.push(p);
    } else {
      stroke = [stroke[0]!, p];
    }
  }

  function endDraw(e: PointerEvent) {
    const s = stroke;
    stroke = null;
    if (!s || !listed) return;
    const g = listed.geometry;
    const start = s[0]!;
    const end = tool === "ink" ? s[s.length - 1]! : local(e);
    const moved = Math.hypot(end.x - start.x, end.y - start.y);
    const color = editor.colorFor(tool);
    const width = editor.width;

    if (tool === "note" || tool === "text") {
      if (moved < 4) editor.prompt = { page: index, x: start.x / scale, y: start.y / scale, mode: tool, initial: "" };
    } else if (tool === "stamp") {
      const at = toPdf(start);
      if (at && editor.stampLabel.trim()) {
        void editor.add(index, { kind: "stamp", label: editor.stampLabel.trim(), at, size: 20, color: editor.stampColor });
      }
    } else if (tool === "sign") {
      // A click places it 180 × 60 pt from there; a drag sets its box.
      const x = Math.min(start.x, end.x) / scale;
      const y = Math.min(start.y, end.y) / scale;
      const big = moved >= 12;
      const box = { x, y, width: big ? Math.abs(end.x - start.x) / scale : 180, height: big ? Math.abs(end.y - start.y) / scale : 60 };
      if (box.width >= 8 && box.height >= 8) void editor.sign(index, viewRectToPdf(g, box));
    } else if (tool === "ink") {
      const points = s.map((p) => toPdf(p)!).filter(Boolean);
      void editor.add(index, { kind: "ink", strokes: [points], color, width });
    } else if (tool === "arrow") {
      if (moved >= 6) void editor.add(index, { kind: "arrow", from: toPdf(start)!, to: toPdf(end)!, color, width });
    } else if (tool === "square" || tool === "circle") {
      const x = Math.min(start.x, end.x) / scale;
      const y = Math.min(start.y, end.y) / scale;
      const w = Math.abs(end.x - start.x) / scale;
      const h = Math.abs(end.y - start.y) / scale;
      if (w >= 3 && h >= 3) {
        void editor.add(index, { kind: "shape", shape: tool, rect: viewRectToPdf(g, { x, y, width: w, height: h }), color, width });
      }
    }
  }

  const preview = $derived.by(() => {
    const s = stroke;
    if (!s || s.length < 1) return null;
    const a = s[0]!;
    const b = s[s.length - 1]!;
    return { a, b, points: s.map((p) => `${p.x},${p.y}`).join(" ") };
  });

  const prompt = $derived(editor.prompt?.page === index ? editor.prompt : null);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="annot-layer"
  class:capturing
  class:text-tool={tool === "text"}
  bind:this={layer}
  onpointerdown={startDraw}
  onpointermove={moveDraw}
  onpointerup={endDraw}
  onpointercancel={() => (stroke = null)}
>
  {#each boxes as b (b.a.index)}
    {@const moving = drag?.index === b.a.index}
    <div
      class="box"
      class:markup={b.markup}
      class:selected={isSelected(b.a)}
      class:movable={tool === "select" && !b.markup}
      style:left="{b.x}px"
      style:top="{b.y}px"
      style:width="{b.w}px"
      style:height="{b.h}px"
      style:transform={moving
        ? `translate(${drag!.dx}px, ${drag!.dy}px)`
        : nudge.key === b.a.index
          ? `translate(${nudge.dx * scale}px, ${nudge.dy * scale}px)`
          : null}
      title={b.a.contents ?? ""}
      role="button"
      data-annot={b.a.index}
      tabindex={tool === "select" ? 0 : -1}
      aria-label={describeAnnotation(b.a)}
      aria-describedby="annot-keys"
      onfocus={() => tool === "select" && (editor.selected = { page: index, index: b.a.index })}
      onblur={() => nudge.flush()}
      onkeydown={(e) => onBoxKey(e, b.a)}
      onpointerdown={(e) => startDrag(e, b.a)}
      onpointermove={moveDrag}
      onpointerup={endDrag}
      ondblclick={() => editText(b.a)}
    ></div>
  {/each}

  {#if preview}
    {@const color = editor.colorFor(tool)}
    {@const w = Math.max(1, editor.width * scale)}
    <svg class="preview" aria-hidden="true">
      {#if tool === "ink"}
        <polyline points={preview.points} fill="none" stroke={color} stroke-width={w} stroke-linecap="round" stroke-linejoin="round" />
      {:else if tool === "square"}
        <rect
          x={Math.min(preview.a.x, preview.b.x)}
          y={Math.min(preview.a.y, preview.b.y)}
          width={Math.abs(preview.b.x - preview.a.x)}
          height={Math.abs(preview.b.y - preview.a.y)}
          fill="none"
          stroke={color}
          stroke-width={w}
        />
      {:else if tool === "circle"}
        <ellipse
          cx={(preview.a.x + preview.b.x) / 2}
          cy={(preview.a.y + preview.b.y) / 2}
          rx={Math.abs(preview.b.x - preview.a.x) / 2}
          ry={Math.abs(preview.b.y - preview.a.y) / 2}
          fill="none"
          stroke={color}
          stroke-width={w}
        />
      {:else if tool === "arrow"}
        <line x1={preview.a.x} y1={preview.a.y} x2={preview.b.x} y2={preview.b.y} stroke={color} stroke-width={w} stroke-linecap="round" />
      {/if}
    </svg>
  {/if}

  {#if prompt}
    <TextPromptBox {prompt} {scale} />
  {/if}
</div>

<style>
  .annot-layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .annot-layer.capturing {
    pointer-events: auto;
    cursor: crosshair;
    touch-action: none;
  }
  .annot-layer.text-tool {
    cursor: text;
  }
  .box {
    position: absolute;
    border-radius: 2px;
    pointer-events: none;
  }
  .box.movable {
    pointer-events: auto;
    cursor: move;
  }
  .box.movable:hover {
    outline: 1px solid var(--accent);
    outline-offset: 1px;
  }
  .box:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
  }
  .box.selected {
    outline: 1.5px solid var(--accent);
    outline-offset: 2px;
    background: color-mix(in srgb, var(--accent) 6%, transparent);
  }
  .preview {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
    pointer-events: none;
  }
</style>
