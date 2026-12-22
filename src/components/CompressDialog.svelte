<script lang="ts">
  // Compress: downsample images to what their printed size needs.
  import { contentApi } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { num, t, tn } from "../lib/i18n.svelte";

  let { onClose }: { onClose: () => void } = $props();

  const LEVELS = [
    { id: "screen", label: "Screen", detail: "96 dpi images. Smallest; fine for reading on screen.", maxDpi: 96, quality: 60 },
    { id: "standard", label: "Standard", detail: "150 dpi images. Good on screen and for office printing.", maxDpi: 150, quality: 75 },
    { id: "print", label: "Print", detail: "300 dpi images. For quality printing.", maxDpi: 300, quality: 85 },
  ];
  let level = $state("standard");
  let busy = $state(false);

  const mb = (n: number) =>
    n >= 1e6 ? t("{size} MB", { size: num(n / 1e6, 1, true) }) : t("{size} KB", { size: Math.max(1, Math.round(n / 1e3)) });

  async function apply() {
    const l = LEVELS.find((x) => x.id === level)!;
    busy = true;
    await editor.run(async (doc) => {
      const res = await contentApi.compress(doc, { maxDpi: l.maxDpi, quality: l.quality });
      await editor.apply(res.state);
      const r = res.value;
      editor.notice =
        r.after < r.before
          ? tn(
              r.images,
              "Compressed from {before} to {after} ({n} image made smaller). Save to keep it.",
              "Compressed from {before} to {after} ({n} images made smaller). Save to keep it.",
              { before: mb(r.before), after: mb(r.after) },
            )
          : t("Nothing to make smaller at this level.");
    });
    busy = false;
    onClose();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label={t("Compress")} tabindex="-1">
    <h1>{t("Compress")}</h1>
    <p class="lede">
      {t("Images with more detail than their size on the page needs are made smaller. Drawings and text are not changed. Undo brings the originals back until you save.")}
    </p>
    {#each LEVELS as l (l.id)}
      <label class="level">
        <input type="radio" name="level" value={l.id} bind:group={level} />
        <span><strong>{t(l.label)}</strong><small>{t(l.detail)}</small></span>
      </label>
    {/each}
    <div class="actions">
      <button onclick={onClose}>{t("Cancel")}</button>
      <button class="primary" onclick={apply} disabled={busy}>{busy ? t("Compressing…") : t("Compress")}</button>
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
    width: min(460px, 100%);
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
    margin: 0 0 16px;
    color: var(--muted);
  }
  .level {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 8px 0;
    border-top: 1px solid var(--line);
  }
  .level span {
    display: flex;
    flex-direction: column;
  }
  small {
    color: var(--muted);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
</style>
