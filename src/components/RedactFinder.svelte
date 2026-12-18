<script lang="ts">
  // Find and Redact: a side panel to look for words and personal data,
  // review each finding on the page, and redact the chosen ones at once.
  import { onMount } from "svelte";
  import { KINDS, KIND_NAMES, finder } from "../lib/finder.svelte";
  import { editor } from "../lib/editor.svelte";
  import { t } from "../lib/i18n.svelte";

  let input: HTMLInputElement | undefined = $state();

  onMount(() => input?.focus());

  // Results describe the document as it was: drop them after any edit.
  $effect(() => {
    void editor.version;
    finder.checkVersion();
  });

  const findings = $derived(finder.results?.findings ?? []);

  function onSubmit(event: SubmitEvent) {
    event.preventDefault();
    void finder.run();
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.stopPropagation();
      finder.close();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside class="finder" aria-label={t("Find and redact")} onkeydown={onKeydown}>
  <header>
    <h2>{t("Find and Redact")}</h2>
    <button class="close" aria-label={t("Close")} onclick={() => finder.close()}>×</button>
  </header>

  <form onsubmit={onSubmit}>
    <input bind:this={input} bind:value={finder.query} placeholder={t("Words to find")} aria-label={t("Words to find")} />
    <div class="options">
      <label><input type="checkbox" bind:checked={finder.matchCase} /> {t("Match case")}</label>
      <label><input type="checkbox" bind:checked={finder.wholeWord} /> {t("Whole words")}</label>
    </div>
    <fieldset>
      <legend>{t("Also find")}</legend>
      {#each KINDS as k (k.id)}
        <label><input type="checkbox" bind:checked={finder.kinds[k.id]} /> {t(k.label)}</label>
      {/each}
    </fieldset>
    <button class="primary" type="submit" disabled={!finder.ready || finder.busy}>
      {finder.busy ? t("Finding…") : t("Find")}
    </button>
  </form>

  {#if finder.error}
    <p class="error" role="alert">{finder.error}</p>
  {/if}

  {#if finder.results}
    <div class="summary">
      <span>
        {findings.length === 0
          ? t("Nothing found.")
          : t("{count} found, {chosen} to redact", {
              count: `${findings.length}${finder.results.truncated ? "+" : ""}`,
              chosen: finder.chosen,
            })}
      </span>
      {#if findings.length}
        <span class="all">
          <button class="link" onclick={() => finder.setAll(true)}>{t("All")}</button>
          <button class="link" onclick={() => finder.setAll(false)}>{t("None")}</button>
        </span>
      {/if}
    </div>
    <ul>
      {#each findings as f, i (i)}
        <li class:current={i === finder.current}>
          <input
            type="checkbox"
            checked={finder.on[i]}
            onchange={() => finder.toggle(i)}
            aria-label={t("Redact {text}", { text: f.text })}
          />
          <button class="item" onclick={() => finder.focus(i)}>
            <span class="text">{f.text}</span>
            <span class="where">{t("{kind} · page {n}", { kind: t(KIND_NAMES[f.kind] ?? f.kind), n: f.page + 1 })}</span>
          </button>
        </li>
      {/each}
    </ul>
    {#if findings.length}
      <footer>
        <p class="hint">{t("Each is removed from the file, like a redaction box over it.")}</p>
        <button class="danger-solid" disabled={!finder.chosen || editor.busy} onclick={() => finder.apply()}>
          {t("Redact {n}", { n: finder.chosen })}
        </button>
      </footer>
    {/if}
  {/if}
</aside>

<style>
  .finder {
    width: 300px;
    flex: none;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--surface);
    border-left: 1px solid var(--line);
    font-size: 13px;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 8px 4px 14px;
  }
  h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .close {
    width: 28px;
    height: 28px;
    color: var(--muted);
    font-size: 18px;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 6px 14px 12px;
    border-bottom: 1px solid var(--line);
  }
  form > input {
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
  }
  .options {
    display: flex;
    gap: 12px;
    color: var(--muted);
  }
  fieldset {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px 8px;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    padding: 0 0 4px;
    color: var(--muted);
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  label {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .error {
    margin: 8px 14px;
    color: var(--danger);
  }
  .summary {
    display: flex;
    justify-content: space-between;
    padding: 8px 14px 4px;
    color: var(--muted);
  }
  .all {
    display: flex;
    gap: 8px;
  }
  .link {
    color: var(--accent);
  }
  ul {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    list-style: none;
    margin: 0;
    padding: 0 6px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 4px;
    padding-left: 8px;
    border-radius: var(--radius);
  }
  li:hover {
    background: var(--surface-hover);
  }
  li.current {
    background: var(--accent-soft);
  }
  .item {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    padding: 5px 6px;
    text-align: left;
  }
  .text,
  .where {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .where {
    font-size: 11px;
    color: var(--muted);
  }
  footer {
    padding: 10px 14px 14px;
    border-top: 1px solid var(--line);
  }
  .hint {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: 12px;
  }
  .danger-solid {
    width: 100%;
    padding: 7px;
    border-radius: var(--radius);
    background: #1c1c1e;
    color: #fff;
    font-weight: 600;
  }
  .danger-solid:disabled {
    opacity: 0.4;
  }
</style>
