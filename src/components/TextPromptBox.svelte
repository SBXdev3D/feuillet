<script lang="ts">
  import { onMount } from "svelte";
  import { editor, type TextPrompt } from "../lib/editor.svelte";
  import { modKey } from "../lib/format";
  import { t } from "../lib/i18n.svelte";

  let { prompt, scale }: { prompt: TextPrompt; scale: number } = $props();

  // The text box tool types straight onto the page, at the size and colour it
  // will have; notes and comments get a small card.
  const inline = $derived(prompt.mode === "text" || prompt.mode === "pageText");
  let value = $state("");
  let area: HTMLTextAreaElement;
  let done = false;

  onMount(() => {
    value = prompt.initial;
    area.focus();
    area.select();
  });

  function commit() {
    if (done) return;
    done = true;
    editor.commitPrompt(value);
  }

  function cancel() {
    done = true;
    editor.prompt = null;
  }

  function onKeydown(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      cancel();
    } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      commit();
    }
  }

  const size = $derived(editor.fontSize * scale);
  const placeholder = $derived(
    prompt.mode === "note" ? t("Note") : prompt.mode === "edit" ? t("Text or comment") : t("Type here"),
  );
</script>

<div
  class="prompt"
  class:inline
  style:left="{prompt.x * scale}px"
  style:top="{prompt.y * scale}px"
  onpointerdown={(e) => e.stopPropagation()}
  role="presentation"
>
  <textarea
    bind:this={area}
    bind:value
    {placeholder}
    rows={inline ? Math.max(1, value.split("\n").length) : 4}
    style:font-size={inline ? `${size}px` : null}
    style:color={inline ? editor.textColor : null}
    style:padding={inline ? `${size * 0.3}px` : null}
    onblur={commit}
    onkeydown={onKeydown}
    aria-label={placeholder}
  ></textarea>
  {#if !inline}
    <div class="hint">{t("{keys} to finish · Esc to cancel", { keys: `${modKey}↵` })}</div>
  {/if}
</div>

<style>
  .prompt {
    position: absolute;
    z-index: 5;
    pointer-events: auto;
  }
  textarea {
    display: block;
    font: 13px/1.4 var(--font);
    width: 240px;
    resize: both;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.14);
    outline: none;
  }
  textarea:focus {
    border-color: var(--accent);
  }
  .inline textarea {
    font-family: Helvetica, Arial, sans-serif;
    line-height: 1.25;
    width: auto;
    min-width: 8em;
    field-sizing: content;
    resize: none;
    border: 1px dashed var(--accent);
    border-radius: 0;
    background: transparent;
    box-shadow: none;
  }
  .hint {
    margin-top: 4px;
    font-size: 11px;
    color: var(--muted);
    background: var(--surface);
    padding: 2px 6px;
    border-radius: var(--radius);
    width: fit-content;
  }
</style>
