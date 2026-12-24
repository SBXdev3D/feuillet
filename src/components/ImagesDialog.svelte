<script lang="ts">
  // New PDF from Images and Insert Images: the chosen files in order, page
  // size, fit and margin. One image per page.
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { IMAGE_EXTENSIONS, type ImageLayout, errorMessage, imagesApi } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { session } from "../lib/stores.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { t, tn } from "../lib/i18n.svelte";

  let {
    mode,
    files: initial,
    onClose,
  }: { mode: "new" | "insert"; files: string[]; onClose: () => void } = $props();

  const SIZES: { id: string; label: string; size: { width: number; height: number } | null }[] = [
    { id: "image", label: "Same as each image", size: null },
    { id: "a4", label: "A4", size: { width: 595.28, height: 841.89 } },
    { id: "letter", label: "US Letter", size: { width: 612, height: 792 } },
    { id: "legal", label: "US Legal", size: { width: 612, height: 1008 } },
    { id: "a5", label: "A5", size: { width: 419.53, height: 595.28 } },
  ];
  const MARGINS = [
    { value: 0, label: "None" },
    { value: 18, label: "Small" },
    { value: 36, label: "Medium" },
    { value: 72, label: "Large" },
  ];

  // svelte-ignore state_referenced_locally
  let files = $state<string[]>([...initial]);
  let size = $state(localStorage.getItem("feuillet.imagePage") ?? "a4");
  let fit = $state<"fit" | "fill">("fit");
  let margin = $state(18);
  let autoRotate = $state(true);
  let after = $state(viewer.currentPage + 1);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const fixed = $derived(SIZES.find((s) => s.id === size)?.size ?? null);
  const name = (p: string) => p.split(/[\\/]/).pop() ?? p;
  const pageCount = $derived(viewer.doc?.pageCount ?? 0);

  async function addMore() {
    const picked = await openDialog({ multiple: true, directory: false, filters: [{ name: t("Images"), extensions: IMAGE_EXTENSIONS }] });
    if (Array.isArray(picked)) files = [...files, ...picked];
    else if (typeof picked === "string") files = [...files, picked];
  }

  function move(i: number, by: number) {
    const j = i + by;
    if (j < 0 || j >= files.length) return;
    const next = [...files];
    [next[i], next[j]] = [next[j]!, next[i]!];
    files = next;
  }

  async function go() {
    busy = true;
    error = null;
    localStorage.setItem("feuillet.imagePage", size);
    const layout: ImageLayout = { page: fixed, autoRotate, fit: fixed ? fit : "fit", margin: fixed ? margin : 0 };
    try {
      if (mode === "new") {
        const doc = await imagesApi.toPdf(files, layout);
        await session.openNew(doc);
        editor.notice = tn(files.length, "Made a PDF from {n} image. Save it to keep it.", "Made a PDF from {n} images. Save it to keep it.");
        onClose();
      } else {
        const at = Math.max(0, Math.min(after, pageCount));
        const done = await editor.run(async (doc) => {
          const state = await imagesApi.insert(doc, at, files, layout);
          await editor.apply(state);
          return true;
        });
        if (done) {
          editor.notice = tn(files.length, "Added {n} image as a page.", "Added {n} images as pages.");
          viewer.goToPage(at);
          onClose();
        }
      }
    } catch (err) {
      error = errorMessage(err);
    }
    busy = false;
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !busy && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && !busy && onClose()}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label={mode === "new" ? t("New PDF from Images") : t("Insert Images")} tabindex="-1">
    <h1>{mode === "new" ? t("New PDF from Images") : t("Insert Images")}</h1>
    <p class="lede">{t("One image per page, in this order. JPEG, PNG, GIF, WebP and HEIC.")}</p>

    <ol class="files">
      {#each files as f, i (f + i)}
        <li>
          <span class="n">{i + 1}</span>
          <span class="name" title={f}>{name(f)}</span>
          <button class="icon" aria-label={t("Move {name} up", { name: name(f) })} disabled={i === 0} onclick={() => move(i, -1)}>↑</button>
          <button class="icon" aria-label={t("Move {name} down", { name: name(f) })} disabled={i === files.length - 1} onclick={() => move(i, 1)}>↓</button>
          <button class="icon" aria-label={t("Remove {name}", { name: name(f) })} onclick={() => (files = files.filter((_, j) => j !== i))}>×</button>
        </li>
      {:else}
        <li class="none">{t("No images chosen.")}</li>
      {/each}
    </ol>
    <button onclick={addMore}>{t("Add Images…")}</button>

    <div class="grid">
      <label for="img-size">{t("Page size")}</label>
      <select id="img-size" bind:value={size}>
        {#each SIZES as s (s.id)}<option value={s.id}>{t(s.label)}</option>{/each}
      </select>
      {#if fixed}
        <span></span>
        <label class="check"><input type="checkbox" bind:checked={autoRotate} /> {t("Turn pages to suit each image")}</label>
        <label for="img-fit">{t("Image")}</label>
        <select id="img-fit" bind:value={fit}>
          <option value="fit">{t("Fit the whole image")}</option>
          <option value="fill">{t("Fill the page (cuts off the edges)")}</option>
        </select>
        <label for="img-margin">{t("Margin")}</label>
        <select id="img-margin" bind:value={margin}>
          {#each MARGINS as m (m.value)}<option value={m.value}>{t(m.label)}</option>{/each}
        </select>
      {:else}
        <span></span>
        <p class="note">{t("Each page takes its image's size at its resolution (150 pixels per inch when it records none).")}</p>
      {/if}
      {#if mode === "insert"}
        <label for="img-after">{t("After page")}</label>
        <input id="img-after" type="number" min="0" max={pageCount} bind:value={after} />
      {/if}
    </div>

    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="actions">
      <button onclick={onClose} disabled={busy}>{t("Cancel")}</button>
      <button class="primary" disabled={files.length === 0 || busy} onclick={go}>
        {busy ? t("Working…") : mode === "new" ? t("Create PDF") : t("Insert")}
      </button>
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
    margin: 0 0 14px;
    color: var(--muted);
  }
  .files {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
    max-height: 220px;
    overflow: auto;
    border-top: 1px solid var(--line);
  }
  .files li {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 0;
    border-bottom: 1px solid var(--line);
  }
  .files .none {
    color: var(--muted);
  }
  .n {
    width: 2em;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .icon {
    padding: 2px 7px;
  }
  .grid {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 8px 12px;
    align-items: center;
    margin-top: 18px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .note {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
  input[type="number"] {
    width: 90px;
  }
  .error {
    color: var(--danger);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 22px;
  }
</style>
