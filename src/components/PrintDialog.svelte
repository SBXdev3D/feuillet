<script lang="ts">
  // Print: which pages, and whether annotations print. The system print
  // panel follows, for the printer, copies and paper.
  import { editApi, errorMessage } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { parsePageRanges } from "../lib/ranges";
  import { session } from "../lib/stores.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { t } from "../lib/i18n.svelte";

  let { onClose }: { onClose: () => void } = $props();

  const count = $derived(viewer.doc?.pageCount ?? 0);
  const current = viewer.currentPage;
  let which = $state<"all" | "current" | "range">("all");
  let range = $state("");
  let annotations = $state(true);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const pages = $derived.by((): number[] | string => {
    if (which === "all") return Array.from({ length: count }, (_, i) => i);
    if (which === "current") return [current];
    return parsePageRanges(range, count);
  });

  async function print() {
    const list = pages;
    const doc = session.doc;
    if (typeof list === "string" || !doc) return;
    busy = true;
    error = null;
    try {
      const title = (doc.fileName ?? `${t("Untitled")}.pdf`).replace(/\.pdf$/i, "");
      const how = await editApi.print(doc.id, list, annotations, title);
      if (how === "viewer") editor.notice = t("The pages opened in your PDF viewer: print from there.");
      onClose();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label={t("Print")} tabindex="-1">
    <h1>{t("Print")}</h1>
    <p class="lede">{t("Choose the pages here; the printer, copies and paper come next.")}</p>
    <label class="row"><input type="radio" bind:group={which} value="all" /> {t("All pages ({count})", { count })}</label>
    <label class="row"><input type="radio" bind:group={which} value="current" /> {t("Current page ({n})", { n: current + 1 })}</label>
    <label class="row">
      <input type="radio" bind:group={which} value="range" />
      {t("Pages")}
      <input
        class="range"
        bind:value={range}
        placeholder="1-3, 8, 10-"
        aria-label={t("Page ranges")}
        onfocus={() => (which = "range")}
        onkeydown={(e) => e.key === "Enter" && void print()}
      />
    </label>
    {#if which === "range" && range.trim() && typeof pages === "string"}
      <p class="error">{pages}</p>
    {/if}
    <label class="row check">
      <input type="checkbox" bind:checked={annotations} />
      <span>{t("Annotations, stamps and signatures")}<small>{t("Form field values always print; replies and hidden notes never do.")}</small></span>
    </label>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="actions">
      <button onclick={onClose}>{t("Cancel")}</button>
      <button class="primary" disabled={busy || typeof pages === "string"} onclick={print}>{busy ? t("Preparing…") : t("Print…")}</button>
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
    width: min(420px, 100%);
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
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 5px 0;
  }
  .check {
    align-items: flex-start;
    margin-top: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }
  .check span {
    display: flex;
    flex-direction: column;
  }
  small {
    color: var(--muted);
  }
  .range {
    flex: 1;
    padding: 3px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
  }
  .error {
    margin: 2px 0 0 24px;
    color: var(--danger);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
</style>
