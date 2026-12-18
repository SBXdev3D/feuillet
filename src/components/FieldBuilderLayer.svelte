<script lang="ts">
  import { radiogroup } from "../lib/a11y.svelte";
  // The Form tool: drag a box to add a field, or click a field to change or
  // delete it. Filling fields is the Select tool's job (FormLayer).
  import { tick } from "svelte";
  import { editApi, type FormField, type NewField, type Rect } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { toView, viewRectToPdf } from "../lib/geometry";
  import { links } from "../lib/links.svelte";
  import { forms } from "../lib/pages.svelte";
  import { session } from "../lib/stores.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { t } from "../lib/i18n.svelte";

  let { index }: { index: number } = $props();

  type Kind = NewField["kind"];
  interface Draft {
    /** null for a new field. */
    from: FormField | null;
    rect: Rect;
    kind: Kind;
    name: string;
    required: boolean;
    multiline: boolean;
    editable: boolean;
    options: string;
  }

  let layer: HTMLDivElement;
  const active = $derived(editor.tool === "fields");
  const scale = $derived(viewer.layout.scale);

  // Page geometry comes with the page's links, which every page has.
  $effect(() => {
    if (active) void links.load(session.doc?.id ?? -1, index, editor.version);
  });
  const geometry = $derived(active ? (links.get(index)?.geometry ?? null) : null);

  const boxes = $derived.by(() => {
    if (!geometry) return [];
    return (forms.byPage.get(index) ?? []).map((p) => {
      const r = toView(geometry, p.widget.rect);
      return { p, x: r.x * scale, y: r.y * scale, w: r.width * scale, h: r.height * scale };
    });
  });

  let draft = $state<Draft | null>(null);
  $effect(() => {
    if (!active) draft = null;
  });

  const LABELS: Record<Kind, string> = { text: "Text", checkbox: "Checkbox", comboBox: "Dropdown", listBox: "List" };
  const PREFIX: Record<Kind, string> = { text: "Text", checkbox: "Check", comboBox: "Dropdown", listBox: "List" };
  // Fields of these kinds can be deleted here but not edited.
  const NOT_EDITABLE: Record<string, string> = {
    radio: "{name} is a radio button field; it can be deleted but not edited here.",
    button: "{name} is a button field; it can be deleted but not edited here.",
    signature: "{name} is a signature field; it can be deleted but not edited here.",
    unknown: "{name} is a unknown field; it can be deleted but not edited here.",
  };
  let lastKind: Kind = "text";

  function freeName(kind: Kind): string {
    const taken = new Set(forms.fields.map((f) => f.name));
    for (let n = 1; ; n++) if (!taken.has(`${PREFIX[kind]}${n}`)) return `${PREFIX[kind]}${n}`;
  }

  // ---- Drawing --------------------------------------------------------------------
  let drag = $state<{ x0: number; y0: number; x1: number; y1: number } | null>(null);

  function local(e: PointerEvent) {
    const r = layer.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  function down(e: PointerEvent) {
    if (!active || e.button !== 0 || e.target !== layer) return;
    const p = local(e);
    drag = { x0: p.x, y0: p.y, x1: p.x, y1: p.y };
    try {
      layer.setPointerCapture(e.pointerId);
    } catch {
      // gone already
    }
  }

  function move(e: PointerEvent) {
    if (drag) drag = { ...drag, ...{ x1: local(e).x, y1: local(e).y } };
  }

  async function up() {
    const d = drag;
    drag = null;
    if (!d || !geometry) return;
    let w = Math.abs(d.x1 - d.x0) / scale;
    let h = Math.abs(d.y1 - d.y0) / scale;
    let x = Math.min(d.x0, d.x1) / scale;
    let y = Math.min(d.y0, d.y1) / scale;
    if (w < 3 && h < 3) {
      // A click: a field of the usual size, there.
      const small = lastKind === "checkbox";
      w = small ? 14 : 160;
      h = small ? 14 : lastKind === "listBox" ? 60 : 22;
    } else if (w < 6 || h < 6) {
      draft = null;
      return;
    }
    x = Math.min(x, geometry.width - w);
    y = Math.min(y, geometry.height - h);
    const rect = viewRectToPdf(geometry, { x, y, width: w, height: h });
    draft = { from: null, rect, kind: lastKind, name: freeName(lastKind), required: false, multiline: false, editable: false, options: "" };
    await tick();
    layer.querySelector<HTMLInputElement>(".field-editor input")?.select();
  }

  function pick(e: MouseEvent, f: FormField, rect: Rect) {
    e.stopPropagation();
    const kind: Kind | null =
      f.kind === "text" ? "text" : f.kind === "checkbox" ? "checkbox" : f.kind === "comboBox" ? "comboBox" : f.kind === "listBox" ? "listBox" : null;
    if (!kind) {
      editor.notice = t(NOT_EDITABLE[f.kind] ?? NOT_EDITABLE.unknown!, { name: f.name });
    }
    draft = {
      from: f,
      rect,
      kind: kind ?? "text",
      name: f.name.split(".").pop() ?? f.name,
      required: f.required,
      multiline: f.multiline,
      editable: f.editable,
      options: f.options.join("\n"),
    };
  }

  // ---- The editor popover ------------------------------------------------------------
  const where = $derived.by(() => {
    if (!draft || !geometry) return null;
    const r = toView(geometry, draft.rect);
    const below = (r.y + r.height) * scale + 6;
    return { x: r.x * scale, y: below, box: { x: r.x * scale, y: r.y * scale, w: r.width * scale, h: r.height * scale } };
  });
  const editable = $derived(!draft?.from || ["text", "checkbox", "comboBox", "listBox"].includes(draft.from.kind));

  function spec(d: Draft) {
    const options = d.options.split("\n").map((o) => o.trim()).filter(Boolean);
    const field: NewField =
      d.kind === "text"
        ? { kind: "text", multiline: d.multiline }
        : d.kind === "checkbox"
          ? { kind: "checkbox" }
          : d.kind === "comboBox"
            ? { kind: "comboBox", options, editable: d.editable }
            : { kind: "listBox", options };
    return { name: d.name.trim(), field, required: d.required };
  }

  const problem = $derived.by(() => {
    if (!draft) return null;
    const name = draft.name.trim();
    if (!name) return "Give the field a name.";
    if (name.includes(".")) return "Names can't contain a dot.";
    const full = draft.from?.name.includes(".") ? `${draft.from.name.slice(0, draft.from.name.lastIndexOf(".") + 1)}${name}` : name;
    if (full !== draft.from?.name && forms.fields.some((f) => f.name === full)) return "Another field has this name.";
    if ((draft.kind === "comboBox" || draft.kind === "listBox") && !draft.options.trim()) return "Add at least one option.";
    return null;
  });

  function save() {
    const d = draft;
    if (!d || problem) return;
    draft = null;
    lastKind = d.kind;
    void editor.run(async (doc) => {
      const state = d.from ? await editApi.updateField(doc, d.from.name, spec(d)) : await editApi.addField(doc, index, d.rect, spec(d));
      await editor.apply(state);
    });
  }

  function remove() {
    const d = draft;
    if (!d?.from) return;
    draft = null;
    const name = d.from.name;
    void editor.run(async (doc) => editor.apply(await editApi.deleteField(doc, name)));
  }

  function keys(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      draft = null;
    } else if (e.key === "Enter" && !(e.target instanceof HTMLTextAreaElement)) save();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="field-layer"
  class:active
  bind:this={layer}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={() => (drag = null)}
>
  {#if active}
    {#each boxes as b (`${b.p.field.name}:${b.p.widget.index}`)}
      <button
        class="field"
        class:selected={draft?.from?.name === b.p.field.name}
        style:left="{b.x}px"
        style:top="{b.y}px"
        style:width="{b.w}px"
        style:height="{b.h}px"
        title={b.p.field.name}
        aria-label={t("Field {name}", { name: b.p.field.name })}
        onpointerdown={(e) => e.stopPropagation()}
        onclick={(e) => pick(e, b.p.field, b.p.widget.rect)}
      ><span>{b.p.field.name}</span></button>
    {/each}
  {/if}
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
    {#if !draft.from}
      <div class="draft" style:left="{where.box.x}px" style:top="{where.box.y}px" style:width="{where.box.w}px" style:height="{where.box.h}px"></div>
    {/if}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="field-editor"
      role="dialog"
      aria-label={draft.from ? t("Edit field") : t("New field")}
      tabindex="-1"
      style:left="{where.x}px"
      style:top="{where.y}px"
      onpointerdown={(e) => e.stopPropagation()}
      onkeydown={keys}
    >
      {#if editable}
        <div class="kinds" use:radiogroup role="radiogroup" aria-label={t("Kind")}>
          {#each Object.keys(LABELS) as Kind[] as k (k)}
            <button
              role="radio"
              aria-checked={draft.kind === k}
              class:on={draft.kind === k}
              disabled={!!draft.from && draft.kind !== k}
              onclick={() => draft && !draft.from && ((draft.kind = k), (draft.name = freeName(k)))}>{t(LABELS[k])}</button
            >
          {/each}
        </div>
        <label class="row">{t("Name")} <input bind:value={draft.name} aria-label={t("Field name")} spellcheck="false" /></label>
        {#if draft.kind === "comboBox" || draft.kind === "listBox"}
          <label class="col"
            >{t("Options, one per line")}
            <textarea bind:value={draft.options} rows="4" aria-label={t("Options")}></textarea>
          </label>
        {/if}
        <div class="checks">
          <label><input type="checkbox" bind:checked={draft.required} /> {t("Required")}</label>
          {#if draft.kind === "text"}<label><input type="checkbox" bind:checked={draft.multiline} /> {t("Several lines")}</label>{/if}
          {#if draft.kind === "comboBox"}<label><input type="checkbox" bind:checked={draft.editable} /> {t("Allow typing")}</label>{/if}
        </div>
        {#if problem && draft.name.trim()}<p class="problem">{t(problem)}</p>{/if}
      {:else}
        <p>{draft.from?.name}</p>
      {/if}
      <div class="actions">
        {#if draft.from}<button class="left" onclick={remove}>{t("Delete")}</button>{/if}
        <button onclick={() => (draft = null)}>{t("Cancel")}</button>
        {#if editable}
          <button class="primary" disabled={!!problem || editor.busy} onclick={save}>{draft.from ? t("Save") : t("Add Field")}</button>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .field-layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .field-layer.active {
    pointer-events: auto;
    cursor: crosshair;
  }
  .field {
    position: absolute;
    padding: 0;
    border: none;
    outline: 1.5px dashed var(--accent);
    background: rgba(62, 99, 221, 0.08);
    pointer-events: auto;
    cursor: pointer;
  }
  .field span {
    position: absolute;
    left: 0;
    bottom: 100%;
    padding: 0 3px;
    font-size: 10px;
    line-height: 14px;
    white-space: nowrap;
    color: #fff;
    background: var(--accent);
    border-radius: 2px 2px 0 0;
  }
  .field.selected {
    outline-style: solid;
    outline-width: 2px;
  }
  .draft {
    position: absolute;
    outline: 2px solid var(--accent);
    background: rgba(62, 99, 221, 0.1);
    pointer-events: none;
  }
  .field-editor {
    position: absolute;
    z-index: 6;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 290px;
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
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .row input {
    flex: 1;
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  input:not([type="checkbox"]),
  textarea {
    padding: 3px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
    font: inherit;
  }
  .checks {
    display: flex;
    gap: 12px;
  }
  .problem {
    margin: 0;
    color: var(--danger);
    font-size: 12px;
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
