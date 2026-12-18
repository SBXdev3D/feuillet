<script lang="ts">
  // Fillable form fields over a page. The page image shows each field's value;
  // a text field turns into a real input while it has focus, and buttons and
  // lists take clicks. Every change is one undoable edit.
  import type { FieldValue } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { toView } from "../lib/geometry";
  import { forms, type PlacedWidget } from "../lib/pages.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { t } from "../lib/i18n.svelte";

  let { index }: { index: number } = $props();

  const scale = $derived(viewer.layout.scale);
  const geometry = $derived(forms.geometry[String(index)]);
  const active = $derived(editor.tool === "select");

  const items = $derived.by(() => {
    const placed = forms.byPage.get(index);
    if (!placed || !geometry) return [];
    return placed
      .filter(({ field }) => !["button", "signature", "unknown"].includes(field.kind))
      .map((p) => {
        const r = toView(geometry, p.widget.rect);
        const h = r.height * scale;
        return { ...p, x: r.x * scale, y: r.y * scale, w: r.width * scale, h };
      });
  });

  function set(p: PlacedWidget, value: FieldValue) {
    void forms.set(p.field.name, value);
  }

  function commitText(p: PlacedWidget, el: HTMLInputElement | HTMLTextAreaElement) {
    if (el.value !== (p.field.value ?? "")) set(p, { kind: "text", text: el.value });
  }

  function onTextKey(e: KeyboardEvent, p: PlacedWidget) {
    const el = e.currentTarget as HTMLInputElement | HTMLTextAreaElement;
    if (e.key === "Escape") {
      el.value = p.field.value ?? "";
      el.blur();
    } else if (e.key === "Enter" && (el.tagName === "INPUT" || e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      el.blur();
    }
  }

  function label(p: PlacedWidget): string {
    const base = p.field.name.split(".").at(-1) ?? p.field.name;
    return p.field.required ? t("{name} (required)", { name: base }) : base;
  }

  function fontSize(h: number, multiline: boolean): number {
    return Math.max(9, Math.min(multiline ? 12 * scale : h * 0.62, 14 * scale));
  }
</script>

<div class="form-layer" class:active>
  {#each items as p (`${p.field.name}:${p.widget.index}`)}
    {@const f = p.field}
    {@const ro = f.readOnly}
    {#if f.kind === "text" || (f.kind === "comboBox" && f.editable)}
      {#if f.multiline}
        <textarea
          class="field text"
          style:left="{p.x}px"
          style:top="{p.y}px"
          style:width="{p.w}px"
          style:height="{p.h}px"
          style:font-size="{fontSize(p.h, true)}px"
          value={f.value ?? ""}
          readonly={ro}
          aria-label={label(p)}
          title={label(p)}
          onblur={(e) => commitText(p, e.currentTarget)}
          onkeydown={(e) => onTextKey(e, p)}
        ></textarea>
      {:else}
        <input
          class="field text"
          type={f.password ? "password" : "text"}
          list={f.kind === "comboBox" ? `opts-${index}-${p.widget.index}` : undefined}
          style:left="{p.x}px"
          style:top="{p.y}px"
          style:width="{p.w}px"
          style:height="{p.h}px"
          style:font-size="{fontSize(p.h, false)}px"
          value={f.value ?? ""}
          readonly={ro}
          aria-label={label(p)}
          title={label(p)}
          onblur={(e) => commitText(p, e.currentTarget)}
          onkeydown={(e) => onTextKey(e, p)}
        />
        {#if f.kind === "comboBox"}
          <datalist id="opts-{index}-{p.widget.index}">
            {#each f.options as o (o)}<option value={o}></option>{/each}
          </datalist>
        {/if}
      {/if}
    {:else if f.kind === "checkbox"}
      <button
        class="field toggle"
        style:left="{p.x}px"
        style:top="{p.y}px"
        style:width="{p.w}px"
        style:height="{p.h}px"
        role="checkbox"
        aria-checked={p.widget.checked}
        aria-label={label(p)}
        title={label(p)}
        disabled={ro}
        onclick={() => set(p, { kind: "checked", checked: !p.widget.checked })}
      ></button>
    {:else if f.kind === "radio"}
      <button
        class="field toggle"
        style:left="{p.x}px"
        style:top="{p.y}px"
        style:width="{p.w}px"
        style:height="{p.h}px"
        role="radio"
        aria-checked={p.widget.checked}
        aria-label={t("{label}: {value}", { label: label(p), value: p.widget.exportValue ?? "" })}
        title={t("{label}: {value}", { label: label(p), value: p.widget.exportValue ?? "" })}
        disabled={ro || !p.widget.exportValue}
        onclick={() => !p.widget.checked && p.widget.exportValue && set(p, { kind: "choice", value: p.widget.exportValue })}
      ></button>
    {:else if f.kind === "comboBox" || f.kind === "listBox"}
      <select
        class="field choice"
        style:left="{p.x}px"
        style:top="{p.y}px"
        style:width="{p.w}px"
        style:height="{p.h}px"
        aria-label={label(p)}
        title={label(p)}
        disabled={ro}
        value={f.value ?? ""}
        onchange={(e) => set(p, { kind: "choice", value: e.currentTarget.value })}
      >
        {#if f.value === null}<option value="" disabled></option>{/if}
        {#each f.options as o (o)}<option value={o}>{o}</option>{/each}
      </select>
    {/if}
  {/each}
</div>

<style>
  .form-layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .field {
    position: absolute;
    box-sizing: border-box;
    margin: 0;
    padding: 0 2px;
    border: none;
    border-radius: 1px;
    background: rgb(70 120 230 / 0.09);
    pointer-events: none;
  }
  .active .field:not(:disabled):not([readonly]) {
    pointer-events: auto;
  }
  .active .field:not(:disabled):not([readonly]):hover {
    outline: 1px solid var(--accent);
  }
  .field:disabled,
  .field[readonly] {
    background: none;
  }
  /* The page image already shows the value; the input shows it only while
     editing, so the two never sit on top of each other. */
  .text {
    color: transparent;
    font-family: Helvetica, Arial, sans-serif;
    resize: none;
    line-height: 1.2;
  }
  .text:focus {
    color: #000;
    background: #fff;
    outline: 2px solid var(--accent);
    caret-color: #000;
  }
  textarea.text {
    padding-top: 2px;
  }
  .toggle {
    cursor: pointer;
  }
  .toggle:focus-visible,
  .choice:focus-visible {
    outline: 2px solid var(--accent);
  }
  .choice {
    opacity: 1;
    color: transparent;
    appearance: none;
    cursor: pointer;
  }
  .choice option {
    color: #000;
  }
</style>
