<script lang="ts">
  import { radiogroup } from "../lib/a11y.svelte";
  // Create the signature kept for reuse: drawn, typed or from an image.
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";
  import { editApi, errorMessage } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { t } from "../lib/i18n.svelte";

  let { onClose }: { onClose: () => void } = $props();

  type Mode = "draw" | "type" | "image";
  let mode = $state<Mode>("draw");
  let canvas = $state<HTMLCanvasElement | null>(null);
  let typed = $state("");
  let image = $state<{ bytes: number[]; url: string } | null>(null);
  let drawn = $state(false);
  let error = $state<string | null>(null);
  let busy = $state(false);

  const W = 520;
  const H = 170;
  const FONT = '"Snell Roundhand", "Apple Chancery", "Brush Script MT", "Segoe Script", cursive';

  function ctx() {
    const c = canvas?.getContext("2d");
    if (c) {
      c.lineWidth = 2.6;
      c.lineCap = "round";
      c.lineJoin = "round";
      c.strokeStyle = "#111";
      c.fillStyle = "#111";
    }
    return c;
  }

  function clear() {
    const c = ctx();
    c?.clearRect(0, 0, W * 2, H * 2);
    drawn = false;
  }

  onMount(() => {
    if (canvas) {
      canvas.width = W * 2;
      canvas.height = H * 2;
      ctx()?.scale(2, 2);
    }
  });

  // Drawing with the pointer, smoothed through midpoints.
  let last: { x: number; y: number } | null = null;
  let mid: { x: number; y: number } | null = null;
  function at(e: PointerEvent) {
    const r = canvas!.getBoundingClientRect();
    return { x: ((e.clientX - r.left) * W) / r.width, y: ((e.clientY - r.top) * H) / r.height };
  }
  function down(e: PointerEvent) {
    if (mode !== "draw") return;
    canvas?.setPointerCapture(e.pointerId);
    last = mid = at(e);
    const c = ctx();
    c?.beginPath();
    c?.arc(last.x, last.y, 1.2, 0, Math.PI * 2);
    c?.fill();
    drawn = true;
  }
  function move(e: PointerEvent) {
    if (!last || !mid) return;
    const p = at(e);
    const m = { x: (last.x + p.x) / 2, y: (last.y + p.y) / 2 };
    const c = ctx();
    if (!c) return;
    c.beginPath();
    c.moveTo(mid.x, mid.y);
    c.quadraticCurveTo(last.x, last.y, m.x, m.y);
    c.stroke();
    last = p;
    mid = m;
  }
  function up() {
    last = mid = null;
  }

  // Typed: drawn in a handwriting font.
  $effect(() => {
    if (mode !== "type" || !canvas) return;
    const text = typed;
    const c = ctx();
    if (!c) return;
    c.clearRect(0, 0, W, H);
    let size = 64;
    c.font = `${size}px ${FONT}`;
    while (size > 20 && c.measureText(text).width > W - 40) {
      size -= 4;
      c.font = `${size}px ${FONT}`;
    }
    c.textBaseline = "middle";
    c.fillText(text, 20, H / 2);
  });

  $effect(() => {
    if (mode === "draw" || mode === "type") clear();
  });

  async function pickImage() {
    const path = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: t("Images"), extensions: ["png", "jpg", "jpeg", "gif", "webp"] }],
    });
    if (typeof path !== "string") return;
    try {
      const bytes = await editApi.readImageFile(path);
      if (image) URL.revokeObjectURL(image.url);
      image = { bytes, url: URL.createObjectURL(new Blob([new Uint8Array(bytes)])) };
      error = null;
    } catch (err) {
      error = errorMessage(err);
    }
  }

  /** The canvas as a PNG, trimmed to what was drawn. */
  async function canvasPng(): Promise<number[] | null> {
    const c = canvas;
    const g = c?.getContext("2d");
    if (!c || !g) return null;
    const { data, width, height } = g.getImageData(0, 0, c.width, c.height);
    let [x0, y0, x1, y1] = [width, height, -1, -1];
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        if (data[(y * width + x) * 4 + 3]! > 8) {
          x0 = Math.min(x0, x);
          x1 = Math.max(x1, x);
          y0 = Math.min(y0, y);
          y1 = Math.max(y1, y);
        }
      }
    }
    if (x1 < 0) return null;
    const pad = 8;
    x0 = Math.max(0, x0 - pad);
    y0 = Math.max(0, y0 - pad);
    x1 = Math.min(width - 1, x1 + pad);
    y1 = Math.min(height - 1, y1 + pad);
    const out = document.createElement("canvas");
    out.width = x1 - x0 + 1;
    out.height = y1 - y0 + 1;
    out.getContext("2d")!.drawImage(c, x0, y0, out.width, out.height, 0, 0, out.width, out.height);
    const blob = await new Promise<Blob | null>((r) => out.toBlob(r, "image/png"));
    return blob ? Array.from(new Uint8Array(await blob.arrayBuffer())) : null;
  }

  const ready = $derived(mode === "image" ? !!image : mode === "type" ? !!typed.trim() : drawn);

  async function save() {
    busy = true;
    error = null;
    try {
      const bytes = mode === "image" ? image!.bytes : await canvasPng();
      if (!bytes) throw new Error(t("Nothing to save yet."));
      await editApi.saveSignature(bytes);
      editor.setSignature(bytes);
      onClose();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  async function forget() {
    await editApi.forgetSignature();
    editor.setSignature([]);
    onClose();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label={t("Signature")} tabindex="-1">
    <h1>{t("Your Signature")}</h1>
    <p class="lede">{t("Kept on this computer and reused each time you sign. Placed signatures are images, not certified digital signatures.")}</p>
    <div class="segmented" use:radiogroup role="radiogroup" aria-label={t("How")}>
      {#each [["draw", "verb|Draw"], ["type", "verb|Type"], ["image", "Image"]] as [id, label] (id)}
        <button role="radio" aria-checked={mode === id} class:on={mode === id} onclick={() => (mode = id as Mode)}>{t(label!)}</button>
      {/each}
    </div>

    {#if mode === "type"}
      <input class="typed" bind:value={typed} placeholder={t("Type your name")} aria-label={t("Your name")} />
    {/if}
    <div class="pad" class:hidden={mode === "image"}>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <canvas
        bind:this={canvas}
        style:width="{W}px"
        style:height="{H}px"
        onpointerdown={down}
        onpointermove={move}
        onpointerup={up}
        onpointercancel={up}
      ></canvas>
      {#if mode === "draw"}
        <span class="baseline"></span>
        <button class="clear" onclick={clear} disabled={!drawn}>{t("Clear")}</button>
      {/if}
    </div>
    {#if mode === "image"}
      <div class="pad image">
        {#if image}<img src={image.url} alt={t("Chosen signature")} />{/if}
        <button onclick={pickImage}>{image ? t("Choose Another…") : t("Choose Image…")}</button>
      </div>
    {/if}

    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <div class="actions">
      {#if editor.signatureUrl}
        <button class="left" onclick={forget}>{t("Forget Saved Signature")}</button>
      {/if}
      <button onclick={onClose}>{t("Cancel")}</button>
      <button class="primary" onclick={save} disabled={!ready || busy}>{t("Save")}</button>
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 10;
    display: grid;
    place-items: center;
    padding: 24px;
    background: rgba(0, 0, 0, 0.18);
  }
  .sheet {
    width: min(600px, 100%);
    padding: 28px 32px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.18);
  }
  h1 {
    margin: 0 0 6px;
    font-size: 20px;
    font-weight: 600;
  }
  .lede {
    margin: 0 0 14px;
    color: var(--muted);
  }
  .segmented {
    display: flex;
    gap: 2px;
    margin-bottom: 10px;
  }
  .segmented button {
    padding: 3px 10px;
    color: var(--muted);
  }
  .segmented button.on {
    color: var(--text);
    background: var(--surface-hover);
  }
  .typed {
    width: 100%;
    box-sizing: border-box;
    margin-bottom: 8px;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
  }
  .pad {
    position: relative;
    width: 520px;
    max-width: 100%;
    height: 170px;
    background: #fff;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  .pad.hidden {
    display: none;
  }
  canvas {
    display: block;
    touch-action: none;
    cursor: crosshair;
  }
  .baseline {
    position: absolute;
    left: 24px;
    right: 24px;
    bottom: 40px;
    border-bottom: 1px dashed #bbb;
    pointer-events: none;
  }
  .clear {
    position: absolute;
    right: 6px;
    top: 6px;
  }
  .image {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }
  .image img {
    max-width: 90%;
    max-height: 110px;
    object-fit: contain;
  }
  .error {
    color: var(--danger);
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 16px;
    justify-content: flex-end;
  }
  .actions .left {
    margin-right: auto;
  }
</style>
