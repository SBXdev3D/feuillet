<script lang="ts">
  import { radiogroup } from "../lib/a11y.svelte";
  // Links on the page. With Select, a click follows one. With the Link tool,
  // drag a box to add a link, or click one to change or delete it.
  import { tick } from "svelte";
  import type { Link, LinkTarget } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { toView, viewRectToPdf } from "../lib/geometry";
  import { describe, links } from "../lib/links.svelte";
  import { session } from "../lib/stores.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { t } from "../lib/i18n.svelte";

  let { index }: { index: number } = $props();

  let layer: HTMLDivElement;
  const tool = $derived(editor.tool);
  const editing = $derived(tool === "link");
  const active = $derived(tool === "select" || editing);
  const scale = $derived(viewer.layout.scale);

  $effect(() => {
    if (active) void links.load(session.doc?.id ?? -1, index, editor.version);
  });
  $effect(() => {
    if (!editing && links.editing?.page === index) links.editing = null;
  });

  const page = $derived(active ? links.get(index) : null);
  const boxes = $derived.by(() => {
    if (!page) return [];
    return page.links.map((l) => {
      const r = toView(page.geometry, l.rect);
      return { l, x: r.x * scale, y: r.y * scale, w: r.width * scale, h: r.height * scale };
    });
  });

  // ---- Drawing a new link ---------------------------------------------------------
  let drag = $state<{ x0: number; y0: number; x1: number; y1: number } | null>(null);

  function local(e: PointerEvent) {
    const r = layer.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  function down(e: PointerEvent) {
    if (!editing || e.button !== 0 || e.target !== layer) return;
    const p = local(e);
    drag = { x0: p.x, y0: p.y, x1: p.x, y1: p.y };
    try {
      layer.setPointerCapture(e.pointerId);
    } catch {
      // gone already
    }
  }

  function move(e: PointerEvent) {
    if (!drag) return;
    const p = local(e);
    drag = { ...drag, x1: p.x, y1: p.y };
  }

  async function up() {
    const d = drag;
    drag = null;
    if (!d || !page) return;
    const x = Math.min(d.x0, d.x1);
    const y = Math.min(d.y0, d.y1);
    const w = Math.abs(d.x1 - d.x0);
    const h = Math.abs(d.y1 - d.y0);
    if (w < 6 || h < 6) {
      links.editing = null;
      return;
    }
    const rect = viewRectToPdf(page.geometry, { x: x / scale, y: y / scale, width: w / scale, height: h / scale });
    const next = Math.min(index + 1, (session.doc?.pages.length ?? 1) - 1);
    links.editing = { page: index, index: null, rect, target: { kind: "page", page: next } };
    await tick();
    layer.querySelector<HTMLInputElement>(".link-editor input")?.focus();
  }

  function pick(e: MouseEvent, l: Link) {
    e.stopPropagation();
    if (editing) {
      links.editing = { page: index, index: l.index, rect: l.rect, target: l.target.kind === "other" ? { kind: "page", page: 0 } : l.target };
    } else {
      links.follow(l);
    }
  }

  // ---- The editor popover --------------------------------------------------------
  const draft = $derived(links.editing?.page === index ? links.editing : null);
  const where = $derived.by(() => {
    if (!draft || !page) return null;
    const r = toView(page.geometry, draft.rect);
    return { x: r.x * scale, y: (r.y + r.height) * scale + 6, box: { x: r.x * scale, y: r.y * scale, w: r.width * scale, h: r.height * scale } };
  });
  let url = $state("");
  let pageText = $state("");
  $effect(() => {
    const t = draft?.target;
    if (!t) return;
    url = t.kind === "uri" ? t.uri : "https://";
    pageText = String((t.kind === "page" ? t.page : 0) + 1);
  });

  function setKind(kind: "page" | "uri") {
    if (!draft) return;
    const target: LinkTarget = kind === "page" ? { kind, page: Math.max(0, Number(pageText) - 1 || 0) } : { kind, uri: url };
    links.editing = { ...draft, target };
  }

  const pageCount = $derived(session.doc?.pages.length ?? 1);
  const valid = $derived.by(() => {
    if (!draft) return false;
    if (draft.target.kind === "page") {
      const n = Number(pageText);
      return Number.isInteger(n) && n >= 1 && n <= pageCount;
    }
    return /^(https?:\/\/[^\s]+\.[^\s]+|mailto:[^\s]+@[^\s]+)$/i.test(url.trim());
  });

  function save() {
    if (!draft || !valid) return;
    links.editing = {
      ...draft,
      target: draft.target.kind === "page" ? { kind: "page", page: Number(pageText) - 1 } : { kind: "uri", uri: url.trim() },
    };
    void links.save();
  }

  function keys(e: KeyboardEvent) {
    if (e.key === "Enter") save();
    else if (e.key === "Escape") links.editing = null;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="link-layer"
  class:editing
  bind:this={layer}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={() => (drag = null)}
>
  {#each boxes as b (b.l.index)}
    <button
      class="link"
      class:selected={draft?.index === b.l.index}
      style:left="{b.x}px"
      style:top="{b.y}px"
      style:width="{b.w}px"
      style:height="{b.h}px"
      title={describe(b.l.target)}
      aria-label={describe(b.l.target)}
      onpointerdown={(e) => e.stopPropagation()}
      onclick={(e) => pick(e, b.l)}
    ></button>
  {/each}
  {#if drag}
    <div
      class="draft"
      style:left="{Math.min(drag.x0, drag.x1)}px"
      style:top="{Math.min(drag.y0, drag.y1)}px"
      style:width="{Math.abs(drag.x1 - drag.x0)}px"
      style:height="{Math.abs(drag.y1 - drag.y0)}px"
    ></div>
  {/if}
  {#if draft && where}
    {#if draft.index === null}
      <div class="draft" style:left="{where.box.x}px" style:top="{where.box.y}px" style:width="{where.box.w}px" style:height="{where.box.h}px"></div>
    {/if}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="link-editor"
      role="dialog"
      aria-label={draft.index === null ? t("New link") : t("Edit link")}
      tabindex="-1"
      style:left="{where.x}px"
      style:top="{where.y}px"
      onpointerdown={(e) => e.stopPropagation()}
      onkeydown={keys}
    >
      <div class="kinds" use:radiogroup role="radiogroup" aria-label={t("Link to")}>
        <button role="radio" aria-checked={draft.target.kind === "page"} class:on={draft.target.kind === "page"} onclick={() => setKind("page")}>{t("Page")}</button>
        <button role="radio" aria-checked={draft.target.kind === "uri"} class:on={draft.target.kind === "uri"} onclick={() => setKind("uri")}>{t("Web or e-mail")}</button>
      </div>
      {#if draft.target.kind === "page"}
        <label>{t("Page")} <input type="number" min="1" max={pageCount} bind:value={pageText} aria-label={t("Page number")} /> {t("of {count}", { count: pageCount })}</label>
      {:else}
        <input class="url" bind:value={url} placeholder={t("https://… or mailto:…")} aria-label={t("Web address")} spellcheck="false" />
      {/if}
      <div class="actions">
        {#if draft.index !== null}<button class="left" onclick={() => links.remove()}>{t("Delete")}</button>{/if}
        <button onclick={() => (links.editing = null)}>{t("Cancel")}</button>
        <button class="primary" disabled={!valid || editor.busy} onclick={save}>{draft.index === null ? t("Add Link") : t("Save")}</button>
      </div>
    </div>
  {/if}
</div>

<style>
  .link-layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .link-layer.editing {
    pointer-events: auto;
    cursor: crosshair;
  }
  .link {
    position: absolute;
    padding: 0;
    border: none;
    background: transparent;
    pointer-events: auto;
    cursor: pointer;
    border-radius: 2px;
  }
  .link:hover {
    background: rgba(62, 99, 221, 0.12);
  }
  .editing .link {
    outline: 1.5px dashed var(--accent);
    background: rgba(62, 99, 221, 0.08);
  }
  .editing .link.selected {
    outline-style: solid;
    outline-width: 2px;
  }
  .draft {
    position: absolute;
    outline: 2px solid var(--accent);
    background: rgba(62, 99, 221, 0.1);
    pointer-events: none;
  }
  .link-editor {
    position: absolute;
    z-index: 6;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 280px;
    padding: 10px;
    background: var(--surface);
    color: var(--text);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: 0 6px 24px rgba(0, 0, 0, 0.18);
    cursor: default;
  }
  .kinds {
    display: flex;
    gap: 2px;
  }
  .kinds button {
    padding: 2px 8px;
    color: var(--muted);
  }
  .kinds button.on {
    color: var(--text);
    background: var(--surface-hover);
  }
  input {
    padding: 3px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
  }
  input[type="number"] {
    width: 64px;
  }
  .url {
    width: 100%;
    box-sizing: border-box;
  }
  .actions {
    display: flex;
    gap: 6px;
    justify-content: flex-end;
  }
  .actions .left {
    margin-right: auto;
  }
</style>
