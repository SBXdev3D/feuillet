<script lang="ts">
  // Files embedded in the document: open, save, add and remove. Opening a
  // file that is not a PDF asks first, and files that could run are only
  // offered for saving.
  import { ask, open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import { attachmentApi, errorMessage, type Attachment } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { formatDate, formatSize } from "../lib/format";
  import { session } from "../lib/stores.svelte";
  import { announcer } from "../lib/a11y.svelte";
  import { t } from "../lib/i18n.svelte";

  let items = $state<Attachment[]>([]);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let busy = $state(false);

  const doc = $derived(session.doc);

  async function load() {
    const d = doc;
    if (!d) {
      items = [];
      return;
    }
    loading = true;
    try {
      const list = await attachmentApi.list(d.id);
      if (session.doc?.id === d.id) {
        items = list;
        error = null;
      }
    } catch (err) {
      error = errorMessage(err);
    } finally {
      loading = false;
    }
  }

  // Again after each edit, undo or redo, and for each document.
  $effect(() => {
    void editor.version;
    void doc?.id;
    void load();
  });

  /** "27 bytes · 23 Dec 2026, 06:29": the size, and the file's date when known. */
  function meta(a: Attachment): string {
    const when = a.modified ?? a.created;
    return when ? `${formatSize(a.size)} · ${formatDate(when)}` : formatSize(a.size);
  }

  async function run(what: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = null;
    try {
      await what();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  function openOne(a: Attachment) {
    void run(async () => {
      const d = doc!;
      const isPdf = a.name.toLowerCase().endsWith(".pdf");
      if (!isPdf) {
        const ok = await ask(
          t("Files attached to a PDF can be harmful. Open “{name}” only if you trust where the document came from.", {
            name: a.name,
          }),
          { title: t("Open Attached File?"), kind: "warning", okLabel: t("Open"), cancelLabel: t("Cancel") },
        );
        if (!ok) return;
      }
      const opened = await attachmentApi.open(d.id, a.index);
      if (opened.kind === "pdf") await session.openPath(opened.path);
      else if (opened.kind === "refused")
        error = t("“{name}” could run a program, so Feuillet won't open it. Save it instead if you trust it.", { name: a.name });
    });
  }

  function saveOne(a: Attachment) {
    void run(async () => {
      const path = await saveDialog({ defaultPath: a.name, title: t("Save Attached File") });
      if (typeof path !== "string") return;
      await attachmentApi.save(doc!.id, a.index, path);
      announcer.say(t("Saved {name}", { name: a.name }));
    });
  }

  function removeOne(a: Attachment) {
    void run(async () => {
      await editor.apply(await attachmentApi.remove(doc!.id, a.index));
      announcer.say(t("Removed {name}", { name: a.name }));
    });
  }

  export function addFile() {
    void run(async () => {
      const picked = await openDialog({ multiple: true, title: t("Attach Files") });
      const paths = typeof picked === "string" ? [picked] : (picked ?? []);
      for (const path of paths) {
        const added = await attachmentApi.add(doc!.id, path);
        await editor.apply(added.state);
        announcer.say(t("Attached {name}", { name: added.value.name }));
      }
    });
  }
</script>

<div class="attachments">
  <div class="bar">
    <span class="title">{t("Attached files")}</span>
    <button onclick={addFile} disabled={!doc || busy}>{t("Attach…")}</button>
  </div>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if items.length}
    <ul class="list" aria-label={t("Attached files")}>
      {#each items as a (a.index + a.name)}
        <li>
          <div class="name" title={a.description ?? a.name}>{a.name}</div>
          <div class="meta">{meta(a)}</div>
          {#if a.description}<div class="desc">{a.description}</div>{/if}
          <div class="actions">
            <button onclick={() => openOne(a)} disabled={busy} aria-label={t("Open {name}", { name: a.name })}>{t("Open")}</button>
            <button onclick={() => saveOne(a)} disabled={busy} aria-label={t("Save {name}…", { name: a.name })}>{t("Save…")}</button>
            <button onclick={() => removeOne(a)} disabled={busy} aria-label={t("Remove {name}", { name: a.name })}>{t("Remove")}</button>
          </div>
        </li>
      {/each}
    </ul>
  {:else if !loading}
    <p class="empty">{t("No files are attached to this document.")}</p>
  {/if}
</div>

<style>
  .attachments {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 6px 6px 0 10px;
  }
  .title {
    font-size: 12px;
    color: var(--muted);
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 6px;
    overflow: auto;
    flex: 1;
  }
  li {
    padding: 8px;
    border-radius: 6px;
  }
  li:hover,
  li:focus-within {
    background: var(--surface-hover);
  }
  .name {
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .meta,
  .desc {
    font-size: 11px;
    color: var(--muted);
    margin-top: 2px;
  }
  .actions {
    display: flex;
    gap: 4px;
    margin-top: 6px;
  }
  .actions button {
    font-size: 11px;
    padding: 2px 6px;
  }
  .empty {
    color: var(--muted);
    padding: 14px;
    font-size: 13px;
  }
  .error {
    color: var(--danger, #c62828);
    font-size: 12px;
    padding: 6px 10px 0;
    margin: 0;
  }
</style>
