<script lang="ts">
  // Remove Hidden Data: what a reader does not see but any PDF tool can find.
  import { onMount } from "svelte";
  import { type Sanitize, type SanitizeReport, contentApi, errorMessage } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { t, tn } from "../lib/i18n.svelte";

  let { doc, onClose }: { doc: number; onClose: () => void } = $props();

  const KINDS: { id: keyof Sanitize; label: string; detail: string }[] = [
    { id: "metadata", label: "Metadata", detail: "Title, author, dates, the apps used, private app data and page thumbnails." },
    { id: "attachments", label: "Attached files", detail: "Files embedded in the document or attached to its pages." },
    { id: "scripts", label: "Scripts and actions", detail: "JavaScript, and actions that open apps, send or import data. Links to web pages stay." },
    { id: "hiddenLayers", label: "Hidden layers", detail: "Content in layers that are turned off. Visible layers become ordinary content." },
  ];

  let found = $state<SanitizeReport | null>(null);
  let chosen = $state<Sanitize>({ metadata: true, attachments: true, scripts: true, hiddenLayers: true });
  let error = $state<string | null>(null);
  let busy = $state(false);

  onMount(async () => {
    try {
      await editor.settle();
      found = await contentApi.hiddenData(doc);
      // Nothing to remove: nothing to tick.
      for (const k of KINDS) chosen[k.id] = found[k.id] > 0;
    } catch (err) {
      error = errorMessage(err);
    }
  });

  const any = $derived(!!found && KINDS.some((k) => chosen[k.id] && found![k.id] > 0));
  const clean = $derived(!!found && KINDS.every((k) => found![k.id] === 0));

  async function remove() {
    busy = true;
    await editor.run(async (id) => {
      const res = await contentApi.sanitize(id, { ...chosen });
      await editor.apply(res.state);
      const total = KINDS.reduce((n, k) => n + res.value[k.id], 0);
      editor.notice = tn(
        total,
        "Removed {n} item of hidden data. Save to make it permanent.",
        "Removed {n} items of hidden data. Save to make it permanent.",
      );
    });
    busy = false;
    if (!editor.error) onClose();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label={t("Remove hidden data")} tabindex="-1">
    <h1>{t("Remove Hidden Data")}</h1>
    <p class="lede">
      {t("What readers don't see but any PDF tool can find. Earlier versions of the document are never kept: Feuillet always saves the whole file afresh.")}
    </p>

    {#if error}
      <p class="error" role="alert">{error}</p>
    {:else if !found}
      <p class="lede">{t("Looking…")}</p>
    {:else}
      <ul>
        {#each KINDS as k (k.id)}
          <li class:none={found[k.id] === 0}>
            <label>
              <input type="checkbox" bind:checked={chosen[k.id]} disabled={found[k.id] === 0} />
              <span class="name">{t(k.label)}</span>
              <span class="count">{found[k.id] === 0 ? t("None") : found[k.id]}</span>
            </label>
            <p>{t(k.detail)}</p>
          </li>
        {/each}
      </ul>
      {#if clean}
        <p class="lede">{t("This document holds none of these.")}</p>
      {/if}
    {/if}

    <div class="actions">
      <button onclick={onClose}>{clean ? t("Done") : t("Cancel")}</button>
      {#if !clean}
        <button class="primary" disabled={!any || busy} onclick={remove}>{t("Remove")}</button>
      {/if}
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
    width: min(520px, 100%);
    max-height: 100%;
    overflow: auto;
    padding: 32px 36px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.18);
  }
  h1 {
    margin: 0 0 6px;
    font-size: 20px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }
  .lede {
    margin: 0 0 18px;
    color: var(--muted);
  }
  .error {
    color: var(--danger);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    border-top: 1px solid var(--line);
  }
  li {
    padding: 12px 0;
    border-bottom: 1px solid var(--line);
  }
  li.none {
    opacity: 0.55;
  }
  label {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .name {
    flex: 1;
    font-weight: 600;
  }
  .count {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  li p {
    margin: 4px 0 0 24px;
    color: var(--muted);
    font-size: 12px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 22px;
  }
</style>
