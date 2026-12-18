<script lang="ts">
  // Split: each range, or every N pages, becomes its own file in a folder.
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { contentApi, errorMessage } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { parseRangeGroups } from "../lib/ranges";
  import { session } from "../lib/stores.svelte";
  import { t, tn } from "../lib/i18n.svelte";

  let { onClose }: { onClose: () => void } = $props();

  let mode = $state<"ranges" | "every">("every");
  let ranges = $state("");
  let every = $state(1);
  let error = $state<string | null>(null);
  let busy = $state(false);

  const count = $derived(session.doc?.pageCount ?? 0);

  function groups(): number[][] | string {
    if (mode === "ranges") return parseRangeGroups(ranges, count);
    const n = Math.max(1, Math.floor(every));
    const out: number[][] = [];
    for (let p = 0; p < count; p += n) out.push(Array.from({ length: Math.min(n, count - p) }, (_, i) => p + i));
    return out;
  }

  const preview = $derived.by(() => {
    const g = groups();
    return typeof g === "string" ? g : tn(g.length, "{n} file", "{n} files");
  });

  function label(pages: number[]): string {
    const first = pages[0]! + 1;
    const last = pages[pages.length - 1]! + 1;
    const contiguous = pages.every((p, i) => i === 0 || p === pages[i - 1]! + 1);
    if (pages.length === 1) return `page ${first}`;
    return contiguous ? `pages ${first}-${last}` : `pages ${first}…${last}`;
  }

  async function split() {
    const doc = session.doc;
    if (!doc) return;
    const g = groups();
    if (typeof g === "string") {
      error = g;
      return;
    }
    const dir = await openDialog({ directory: true, multiple: false, title: t("Choose a folder for the files") });
    if (typeof dir !== "string") return;
    const stem = (doc.fileName ?? t("Untitled")).replace(/\.pdf$/i, "");
    const sep = dir.includes("\\") && !dir.includes("/") ? "\\" : "/";
    const parts: [number[], string][] = g.map((pages) => [pages, `${dir}${sep}${stem} (${label(pages)}).pdf`]);
    busy = true;
    error = null;
    try {
      await editor.settle();
      const n = await contentApi.split(doc.id, parts);
      editor.notice = tn(n, "Saved {n} file to {dir}.", "Saved {n} files to {dir}.", { dir });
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
  <div class="sheet" role="dialog" aria-modal="true" aria-label={t("Split")} tabindex="-1">
    <h1>{t("Split into Files")}</h1>
    <p class="lede">{t("The open document does not change. Files are named after it, with their pages.")}</p>
    <label class="choice">
      <input type="radio" value="every" bind:group={mode} /> {t("Every")}
      <input type="number" min="1" max={count} bind:value={every} onfocus={() => (mode = "every")} /> {t("pages")}
    </label>
    <label class="choice">
      <input type="radio" value="ranges" bind:group={mode} /> {t("Ranges, one file each:")}
      <input class="wide" bind:value={ranges} placeholder="1-3, 4-10, 11-" onfocus={() => (mode = "ranges")} />
    </label>
    <p class="preview">{preview}</p>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <div class="actions">
      <button onclick={onClose}>{t("Cancel")}</button>
      <button class="primary" onclick={split} disabled={busy}>{t("Choose Folder & Split")}</button>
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
    width: min(480px, 100%);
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
  .lede,
  .preview {
    color: var(--muted);
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 0;
  }
  input[type="number"],
  .wide {
    padding: 4px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
  }
  input[type="number"] {
    width: 60px;
  }
  .wide {
    flex: 1;
  }
  .error {
    color: var(--danger);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 14px;
  }
</style>
