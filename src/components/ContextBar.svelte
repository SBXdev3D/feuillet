<script lang="ts">
  import { radiogroup, colorName } from "../lib/a11y.svelte";
  import type { Color } from "../lib/api";
  import {
    DRAW_TOOLS,
    FONT_SIZES,
    MARKUP_TOOLS,
    PALETTE,
    TOOL_LABELS,
    REDACT_TOOLS,
    SIGN_TOOLS,
    STAMPS,
    isSignTool,
    WIDTHS,
    editor,
    isDrawTool,
    isMarkupTool,
    isRedactTool,
  } from "../lib/editor.svelte";
  import { content } from "../lib/content.svelte";
  import { finder } from "../lib/finder.svelte";
  import { KIND_LABELS } from "../lib/format";
  import { t } from "../lib/i18n.svelte";

  // Shown while a tool is active, or while an annotation is selected.
  const tool = $derived(editor.tool);
  const selected = $derived(editor.tool === "select" ? editor.selectedAnnotation : null);
  const spec = $derived(selected?.spec ?? null);

  const color = $derived(selected ? (selected.color ?? "") : editor.colorFor(tool));
  const width = $derived(spec && "width" in spec ? spec.width : editor.width);
  const size = $derived(spec?.kind === "textBox" ? spec.size : editor.fontSize);
  const showWidth = $derived(selected ? !!spec && "width" in spec : isDrawTool(tool));
  const showSize = $derived(selected ? spec?.kind === "textBox" : tool === "text" || tool === "edit");
  const showColor = $derived(
    selected ? !!spec && spec.kind !== "signature" : tool !== "image" && tool !== "sign" && tool !== "link" && !isRedactTool(tool),
  );
  const picked = $derived(tool === "edit" ? content.object(content.selected) : null);

  function pickColor(c: Color) {
    if (selected) editor.restyle({ color: c });
    else editor.setColorFor(tool, c);
  }

  function pickWidth(e: Event) {
    const w = Number((e.currentTarget as HTMLSelectElement).value);
    if (selected) editor.restyle({ width: w });
    else editor.width = w;
  }

  function pickSize(e: Event) {
    const s = Number((e.currentTarget as HTMLSelectElement).value);
    if (selected) editor.restyle({ size: s });
    else editor.fontSize = s;
  }

  function editText() {
    const s = editor.selected;
    if (s) editor.editText(s.page, s.index);
  }

  const hasText = $derived(selected?.kind === "note" || selected?.kind === "textBox");
</script>

{#if tool !== "select" || selected}
  <div class="context" role="toolbar" aria-label={t("Tool options")}>
    {#if selected}
      <span class="label">{KIND_LABELS[selected.kind] ? t(KIND_LABELS[selected.kind]!) : selected.subtype}</span>
    {:else if isMarkupTool(tool)}
      <div class="segmented" use:radiogroup role="radiogroup" aria-label={t("Markup style")}>
        {#each MARKUP_TOOLS as option (option)}
          <button role="radio" aria-checked={tool === option} class:on={tool === option} onclick={() => editor.setTool(option)}>{t(TOOL_LABELS[option])}</button>
        {/each}
      </div>
    {:else if isRedactTool(tool)}
      <div class="segmented" use:radiogroup role="radiogroup" aria-label={t("Cover style")}>
        {#each REDACT_TOOLS as option (option)}
          <button role="radio" aria-checked={tool === option} class:on={tool === option} onclick={() => editor.setTool(option)}>{t(TOOL_LABELS[option])}</button>
        {/each}
      </div>
    {:else if isSignTool(tool)}
      <div class="segmented" use:radiogroup role="radiogroup" aria-label={t("Sign or stamp")}>
        {#each SIGN_TOOLS as option (option)}
          <button role="radio" aria-checked={tool === option} class:on={tool === option} onclick={() => editor.setTool(option)}>{t(TOOL_LABELS[option])}</button>
        {/each}
      </div>
    {:else if isDrawTool(tool)}
      <div class="segmented" use:radiogroup role="radiogroup" aria-label={t("Shape")}>
        {#each DRAW_TOOLS as option (option)}
          <button role="radio" aria-checked={tool === option} class:on={tool === option} onclick={() => editor.setTool(option)}>{t(TOOL_LABELS[option])}</button>
        {/each}
      </div>
    {:else}
      <span class="label">{t(TOOL_LABELS[tool])}</span>
    {/if}

    {#if showColor}
      <span class="sep"></span>
      <div class="swatches" use:radiogroup role="radiogroup" aria-label={t("Colour")}>
        {#each PALETTE as c (c)}
          <button
            class="swatch"
            role="radio"
            aria-checked={color === c}
            aria-label={t(colorName(c))}
            class:on={color === c}
            style:--c={c}
            onclick={() => pickColor(c)}
          ></button>
        {/each}
      </div>
    {/if}

    {#if showWidth}
      <label class="field">
        {t("Width")}
        <select value={width} onchange={pickWidth}>
          {#each WIDTHS as w (w)}<option value={w}>{w} pt</option>{/each}
          {#if !WIDTHS.includes(width)}<option value={width}>{width} pt</option>{/if}
        </select>
      </label>
    {/if}

    {#if showSize}
      <label class="field">
        {t("Size")}
        <select value={size} onchange={pickSize}>
          {#each FONT_SIZES as s (s)}<option value={s}>{s} pt</option>{/each}
          {#if !FONT_SIZES.includes(size)}<option value={size}>{size} pt</option>{/if}
        </select>
      </label>
    {/if}

    {#if selected}
      <span class="sep"></span>
      <button onclick={editText}>{hasText ? t("Edit text") : t("Comment")}</button>
      <button class="danger" onclick={() => editor.deleteSelected()} title="{t("Delete")} (⌫)">{t("Delete")}</button>
      {#if !spec}
        <span class="hint">{t("Made in another app: you can move, comment or delete it.")}</span>
      {/if}
    {:else if picked?.kind === "image"}
      <span class="sep"></span>
      <button class="danger" onclick={() => content.deleteSelected()} title="{t("Delete")} (⌫)">{t("Delete image")}</button>
      <span class="hint">{t("Drag to move, drag the corner to resize.")}</span>
    {:else if tool === "edit"}
      <span class="hint">{t(
          "Click text to change it (a paragraph opens as one block: ⌘/Ctrl+Enter applies), or empty space to add text. Drag images to move them.",
        )}</span>
    {:else if tool === "image"}
      <span class="hint">{t("Drag a box where the image goes, or click to place it.")}</span>
    {:else if tool === "redact"}
      <label class="check" title={t(
          "Turn the page into an image with the box burned in: removes everything under it, but the page's text is no longer selectable",
        )}>
        <input type="checkbox" bind:checked={editor.redactAsImage} /> {t("As image")}
      </label>
      <button onclick={() => finder.show()}>{t("Find and Redact…")}</button>
      <span class="sep"></span>
      {#if editor.redactAsImage}
        <span class="hint">{t("Drag over what to remove. The page becomes an image with black boxes; its text is no longer selectable.")}</span>
      {:else}
        <span class="hint">{t(
            "Drag over what to remove. Text, images, form fields and annotations under the box are deleted from the file; drawings and text inside pictures are covered.",
          )}</span>
      {/if}
    {:else if tool === "whiteout"}
      <span class="hint">{t("Drag to paint white over an area. What is underneath stays in the file: use Redact to remove it.")}</span>
    {:else if tool === "link"}
      <span class="hint">{t(
          "Drag a box over what should be clickable, then choose a page or web address. Click a link to change or delete it.",
        )}</span>
    {:else if tool === "sign"}
      <span class="sep"></span>
      {#if editor.signatureUrl}
        <img class="sig" src={editor.signatureUrl} alt={t("Your signature")} />
      {/if}
      <button onclick={() => (editor.signatureDialog = true)}>{editor.signatureUrl ? t("Change…") : t("Create Signature…")}</button>
      <span class="hint">{t("Click to place it, or drag a box for its size. Drag it afterwards with Select to move it.")}</span>
    {:else if tool === "stamp"}
      <span class="sep"></span>
      <select
        aria-label={t("Stamp")}
        value={STAMPS.some((s) => s.label === editor.stampLabel) ? editor.stampLabel : "custom"}
        onchange={(e) => {
          const v = e.currentTarget.value;
          const preset = STAMPS.find((s) => s.label === v);
          if (preset) {
            editor.stampLabel = preset.label;
            editor.stampColor = preset.color;
          } else editor.stampLabel = "";
        }}
      >
        {#each STAMPS as s (s.label)}
          <option value={s.label}>{t(s.label)}</option>
        {/each}
        <option value="custom">{t("Other…")}</option>
      </select>
      {#if !STAMPS.some((s) => s.label === editor.stampLabel)}
        <input class="stamp-text" bind:value={editor.stampLabel} placeholder={t("Stamp text")} aria-label={t("Stamp text")} />
      {/if}
      <span class="hint">{t("Click where it goes.")}</span>
    {:else if tool === "text" || tool === "note"}
      <span class="hint">{t("Click on the page to place it.")}</span>
    {:else if isMarkupTool(tool)}
      <span class="hint">{t("Select text to mark it up.")}</span>
    {/if}

    <button class="done" onclick={() => (selected ? (editor.selected = null) : editor.setTool("select"))}>{t("Done")}</button>
  </div>
{/if}

<style>
  .context {
    height: 36px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
    font-size: 12px;
    white-space: nowrap;
    overflow-x: auto;
  }
  .label {
    font-weight: 600;
  }
  .segmented {
    display: flex;
    gap: 2px;
  }
  .segmented button {
    padding: 3px 8px;
    color: var(--muted);
  }
  .segmented button.on {
    color: var(--text);
    background: var(--surface-hover);
  }
  .sig {
    height: 24px;
    max-width: 90px;
    object-fit: contain;
    background: #fff;
    border: 1px solid var(--line);
    border-radius: 3px;
  }
  .stamp-text {
    width: 130px;
    padding: 2px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .sep {
    width: 1px;
    height: 18px;
    background: var(--line);
  }
  .swatches {
    display: flex;
    gap: 4px;
  }
  .swatch {
    width: 18px;
    height: 18px;
    padding: 0;
    border-radius: 4px;
    background: var(--c);
    border: 1px solid rgba(0, 0, 0, 0.15);
  }
  .swatch.on {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .field {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--muted);
  }
  .field select {
    font: inherit;
    color: var(--text);
    background: transparent;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 2px 4px;
  }
  .hint {
    color: var(--muted);
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .danger {
    color: var(--danger);
  }
  .done {
    margin-left: auto;
  }
</style>
