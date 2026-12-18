<script lang="ts">
  // The page's own content, for the content tools. Edit content: click a text
  // run to change it, click empty space to add text, drag an image to move it
  // or its corner to resize it. Image, Redact and White out: drag a box.
  import { tick } from "svelte";
  import type { ContentObject } from "../lib/api";
  import { content } from "../lib/content.svelte";
  import { editor, isContentTool } from "../lib/editor.svelte";
  import { toView, viewRectToPdf, type ViewRect } from "../lib/geometry";
  import { session } from "../lib/stores.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { t, tn } from "../lib/i18n.svelte";
  import { Nudge, announcer, arrowStep, describeObject } from "../lib/a11y.svelte";

  let { index }: { index: number } = $props();

  let layer: HTMLDivElement;
  const tool = $derived(editor.tool);
  const active = $derived(isContentTool(tool));
  const scale = $derived(viewer.layout.scale);

  $effect(() => {
    if (active) void content.load(session.doc?.id ?? -1, index, editor.version);
  });

  const page = $derived(active ? content.get(index) : null);
  const geometry = $derived(active ? content.geometry(index) : null);

  const boxes = $derived.by(() => {
    if (!page || tool !== "edit") return [];
    return page.objects.map((o) => {
      const r = toView(page.geometry, o.rect);
      return { o, x: r.x * scale, y: r.y * scale, w: Math.max(r.width * scale, 4), h: Math.max(r.height * scale, 4) };
    });
  });

  const isSelected = (o: ContentObject) => content.selected?.page === index && content.selected.index === o.index;

  /** Pointer position in page pixels. */
  function local(e: PointerEvent) {
    const r = layer.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  function capture(el: Element, id: number) {
    try {
      el.setPointerCapture(id);
    } catch {
      // The pointer is already gone; the gesture still ends on pointerup.
    }
  }

  /** A box in page pixels → PDF space. */
  function toPdf(b: ViewRect) {
    if (!geometry) return null;
    return viewRectToPdf(geometry, { x: b.x / scale, y: b.y / scale, width: b.width / scale, height: b.height / scale });
  }

  // ---- Gestures -----------------------------------------------------------------

  type Drag =
    | { mode: "box"; x0: number; y0: number; x1: number; y1: number }
    | { mode: "move" | "resize"; o: ContentObject; start: ViewRect; x0: number; y0: number; dx: number; dy: number };
  let drag = $state<Drag | null>(null);

  const preview = $derived.by((): ViewRect | null => {
    const d = drag;
    if (!d) return null;
    if (d.mode === "box") {
      return { x: Math.min(d.x0, d.x1), y: Math.min(d.y0, d.y1), width: Math.abs(d.x1 - d.x0), height: Math.abs(d.y1 - d.y0) };
    }
    if (d.mode === "move") return { ...d.start, x: d.start.x + d.dx, y: d.start.y + d.dy };
    // Resize from the bottom-right corner, keeping the aspect ratio.
    const k = Math.max(0.05, Math.max((d.start.width + d.dx) / d.start.width, (d.start.height + d.dy) / d.start.height));
    return { ...d.start, width: d.start.width * k, height: d.start.height * k };
  });

  function onLayerDown(e: PointerEvent) {
    if (e.button !== 0 || !active || !geometry) return;
    const p = local(e);
    if (tool === "edit") {
      if (content.selected || content.editing) {
        content.selected = null;
        content.editing = null;
        return;
      }
      // Empty space: type new text here.
      e.preventDefault();
      editor.prompt = { page: index, x: p.x / scale, y: p.y / scale, mode: "pageText", initial: "" };
      return;
    }
    e.preventDefault();
    capture(layer, e.pointerId);
    drag = { mode: "box", x0: p.x, y0: p.y, x1: p.x, y1: p.y };
  }

  function onObjectDown(e: PointerEvent, o: ContentObject, box: ViewRect, resize = false) {
    if (e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    content.selected = { page: index, index: o.index };
    if (o.kind === "text") {
      void content.beginEdit(index, o.index);
      return;
    }
    content.editing = null;
    const p = local(e);
    capture(e.currentTarget as Element, e.pointerId);
    drag = { mode: resize ? "resize" : "move", o, start: box, x0: p.x, y0: p.y, dx: 0, dy: 0 };
  }

  function onMove(e: PointerEvent) {
    const d = drag;
    if (!d) return;
    const p = local(e);
    if (d.mode === "box") drag = { ...d, x1: p.x, y1: p.y };
    else drag = { ...d, dx: p.x - d.x0, dy: p.y - d.y0 };
  }

  function onUp() {
    const d = drag;
    const box = preview;
    drag = null;
    if (!d || !box) return;
    if (d.mode === "box") {
      const small = box.width < 6 || box.height < 6;
      if (tool === "image") {
        // A click places the image in a 200 × 150 pt box.
        const r = toPdf(small ? { x: d.x0, y: d.y0, width: 200 * scale, height: 150 * scale } : box);
        if (r) void content.addImage(index, r);
      } else if (!small) {
        const r = toPdf(box);
        if (r && tool === "redact") void content.redact(index, r);
        else if (r && tool === "whiteout") void content.whiteout(index, r);
      }
      return;
    }
    if (Math.abs(d.dx) < 2 && Math.abs(d.dy) < 2) return;
    const r = toPdf(box);
    if (r) void content.move({ page: index, index: d.o.index }, r);
  }

  // ---- The keyboard: Tab to an object, Enter to edit text, arrows to move it
  // (Shift: 10 points), + and - to resize an image, Delete to remove it -------------

  const nudge = new Nudge((key, dx, dy) => {
    const b = boxes.find((x) => x.o.index === key);
    if (!b) return;
    const r = toPdf({ x: b.x + dx * scale, y: b.y + dy * scale, width: b.w, height: b.h });
    refocus = key;
    if (r) void content.move({ page: index, index: key }, r);
    announcer.say(tn(Math.round(Math.hypot(dx, dy)), "Moved {n} point", "Moved {n} points"));
  });

  // The objects reload after a move: keep the keyboard on the same one.
  let refocus = $state<number | null>(null);
  $effect(() => {
    void boxes;
    const want = refocus;
    if (want === null || !layer) return;
    const el = layer.querySelector<HTMLElement>(`[data-object="${want}"]`);
    if (el && document.activeElement !== el && !editor.busy) {
      el.focus();
      refocus = null;
    }
  });

  function onObjectKey(e: KeyboardEvent, b: { o: ContentObject; x: number; y: number; w: number; h: number }) {
    if (e.target !== e.currentTarget) return;
    const step = arrowStep(e);
    if (step && !e.altKey && !e.metaKey && !e.ctrlKey) {
      e.preventDefault();
      e.stopPropagation();
      content.selected = { page: index, index: b.o.index };
      nudge.add(b.o.index, step.dx, step.dy);
    } else if ((e.key === "Enter" || e.key === " ") && b.o.kind === "text") {
      e.preventDefault();
      nudge.flush();
      content.selected = { page: index, index: b.o.index };
      void content.beginEdit(index, b.o.index);
    } else if ((e.key === "+" || e.key === "=" || e.key === "-") && b.o.kind === "image") {
      e.preventDefault();
      nudge.flush();
      const k = e.key === "-" ? 1 / 1.1 : 1.1;
      const r = toPdf({ x: b.x, y: b.y, width: b.w * k, height: b.h * k });
      refocus = b.o.index;
      if (r) void content.move({ page: index, index: b.o.index }, r);
      announcer.say(e.key === "-" ? t("Smaller") : t("Larger"));
    }
  }

  // ---- Editing a text run in place -----------------------------------------------

  const editingBox = $derived.by(() => {
    const ref = content.editing;
    if (!ref || ref.page !== index || ref.paragraph) return null;
    return boxes.find((b) => b.o.index === ref.index) ?? null;
  });

  // A paragraph is edited in a text area over the whole block.
  const paragraphBox = $derived.by(() => {
    const ref = content.editing;
    const p = ref?.paragraph;
    if (!ref || ref.page !== index || !p || !page) return null;
    const r = toView(page.geometry, p.rect);
    return { p, x: r.x * scale, y: r.y * scale, w: r.width * scale, h: r.height * scale };
  });

  let area = $state<HTMLTextAreaElement | null>(null);
  $effect(() => {
    if (paragraphBox && area) void tick().then(() => area?.focus());
  });

  function commitParagraph(value: string) {
    const ref = content.editing;
    if (!ref?.paragraph) return;
    if (value === ref.paragraph.text) {
      content.editing = null;
      return;
    }
    void content.editParagraph(index, ref.paragraph, value);
  }

  function onParagraphKey(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      commitParagraph((e.currentTarget as HTMLTextAreaElement).value);
    } else if (e.key === "Escape") {
      content.editing = null;
    }
  }

  let input = $state<HTMLInputElement | null>(null);
  $effect(() => {
    if (editingBox && input) {
      void tick().then(() => {
        input?.focus();
        input?.select();
      });
    }
  });

  function commitEdit(o: ContentObject, value: string) {
    if (!content.editing) return;
    if (value === o.text) {
      content.editing = null;
      return;
    }
    void content.editText({ page: index, index: o.index }, value);
  }

  function onEditKey(e: KeyboardEvent, o: ContentObject) {
    e.stopPropagation();
    if (e.key === "Enter") {
      e.preventDefault();
      commitEdit(o, (e.currentTarget as HTMLInputElement).value);
    } else if (e.key === "Escape") {
      content.editing = null;
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="content-layer"
  class:active
  class:boxing={tool === "image" || tool === "redact" || tool === "whiteout"}
  bind:this={layer}
  onpointerdown={onLayerDown}
  onpointermove={onMove}
  onpointerup={onUp}
  onpointercancel={() => (drag = null)}
>
  {#each boxes as b (b.o.index)}
    {@const moving = drag && drag.mode !== "box" && drag.o.index === b.o.index ? preview : null}
    <div
      class="obj {b.o.kind}"
      class:selected={isSelected(b.o)}
      style:left="{moving?.x ?? b.x}px"
      style:top="{moving?.y ?? b.y}px"
      style:width="{moving?.width ?? b.w}px"
      style:height="{moving?.height ?? b.h}px"
      style:transform={nudge.key === b.o.index ? `translate(${nudge.dx * scale}px, ${nudge.dy * scale}px)` : null}
      title={b.o.kind === "text"
        ? t("{font}, {size} pt", { font: b.o.font ?? t("Text"), size: Math.round((b.o.size ?? 0) * 10) / 10 })
        : t("Image, {width} × {height} px", { width: b.o.pixels?.[0] ?? "", height: b.o.pixels?.[1] ?? "" })}
      role="button"
      data-object={b.o.index}
      tabindex="0"
      aria-label={describeObject(b.o)}
      aria-describedby="object-keys"
      onfocus={() => (content.selected = { page: index, index: b.o.index })}
      onblur={() => nudge.flush()}
      onkeydown={(e) => onObjectKey(e, b)}
      onpointerdown={(e) => onObjectDown(e, b.o, { x: b.x, y: b.y, width: b.w, height: b.h })}
    >
      {#if b.o.kind === "image" && isSelected(b.o)}
        <span
          class="handle"
          onpointerdown={(e) => onObjectDown(e, b.o, { x: b.x, y: b.y, width: b.w, height: b.h }, true)}
          aria-hidden="true"
        ></span>
      {/if}
    </div>
  {/each}

  {#if editingBox}
    {@const o = editingBox.o}
    <input
      bind:this={input}
      class="run-edit"
      style:left="{editingBox.x - 2}px"
      style:top="{editingBox.y - 2}px"
      style:min-width="{editingBox.w + 24}px"
      style:height="{editingBox.h + 4}px"
      style:font-size="{Math.max(8, (o.size ?? 12) * scale * 0.9)}px"
      style:color={o.color ?? "#000"}
      value={o.text ?? ""}
      aria-label={t("Text")}
      onpointerdown={(e) => e.stopPropagation()}
      onkeydown={(e) => onEditKey(e, o)}
      onblur={(e) => commitEdit(o, e.currentTarget.value)}
    />
  {/if}

  {#if paragraphBox}
    {@const pb = paragraphBox}
    <textarea
      bind:this={area}
      class="run-edit paragraph-edit"
      style:left="{pb.x - 4}px"
      style:top="{pb.y - 4}px"
      style:width="{pb.w + 8}px"
      style:min-height="{pb.h + 8}px"
      style:font-size="{Math.max(8, pb.p.size * scale * 0.9)}px"
      value={pb.p.text}
      aria-label={t("Paragraph")}
      title={t("⌘/Ctrl+Enter to apply, Esc to cancel. Return starts a new line.")}
      onpointerdown={(e) => e.stopPropagation()}
      onkeydown={onParagraphKey}
      onblur={(e) => commitParagraph(e.currentTarget.value)}
    ></textarea>
  {/if}

  {#if drag?.mode === "box" && preview}
    <div
      class="box-preview {tool}"
      style:left="{preview.x}px"
      style:top="{preview.y}px"
      style:width="{preview.width}px"
      style:height="{preview.height}px"
    ></div>
  {/if}
</div>

<style>
  .content-layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .content-layer.active {
    pointer-events: auto;
    cursor: text;
  }
  .content-layer.boxing {
    cursor: crosshair;
    touch-action: none;
  }
  .obj {
    position: absolute;
    border-radius: 1px;
  }
  .obj.text {
    cursor: text;
  }
  .obj.image {
    cursor: move;
  }
  .obj:hover {
    outline: 1px dashed var(--accent);
    outline-offset: 1px;
  }
  .obj.selected {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .handle {
    position: absolute;
    right: -6px;
    bottom: -6px;
    width: 10px;
    height: 10px;
    background: #fff;
    border: 2px solid var(--accent);
    border-radius: 2px;
    cursor: nwse-resize;
  }
  .run-edit {
    position: absolute;
    z-index: 4;
    box-sizing: border-box;
    padding: 0 2px;
    border: none;
    outline: 2px solid var(--accent);
    background: #fff;
    font-family: Helvetica, Arial, sans-serif;
  }
  .paragraph-edit {
    padding: 2px;
    resize: none;
    line-height: 1.25;
    field-sizing: content;
  }
  .box-preview {
    position: absolute;
    pointer-events: none;
  }
  .box-preview.redact {
    background: rgb(0 0 0 / 0.75);
  }
  .box-preview.whiteout {
    background: #fff;
    outline: 1px solid var(--muted);
  }
  .box-preview.image {
    outline: 2px dashed var(--accent);
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
</style>
