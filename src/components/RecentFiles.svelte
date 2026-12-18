<script lang="ts">
  // Recently opened files on the start screen.
  import { session } from "../lib/stores.svelte";
  import { t } from "../lib/i18n.svelte";

  const name = (path: string) => path.split(/[\\/]/).pop() ?? path;

  /** The folder, with the home folder shortened to "~". */
  function folder(path: string): string {
    const dir = path.slice(0, Math.max(0, path.length - name(path).length - 1));
    return dir.replace(/^(\/Users\/[^/]+|\/home\/[^/]+|[A-Za-z]:\\Users\\[^\\]+)/, "~");
  }
</script>

{#if session.recent.length}
  <section class="recent" aria-label={t("Recent files")}>
    <header>
      <h2>{t("Recent")}</h2>
      <button class="link" onclick={() => session.forgetRecent()}>{t("Clear")}</button>
    </header>
    <ul>
      {#each session.recent as file (file.path)}
        <li>
          <button
            class="open"
            title={file.path}
            disabled={session.busy}
            onclick={() => session.openPath(file.path)}
          >
            <span class="name">{name(file.path)}</span>
            <span class="where">{folder(file.path)}</span>
          </button>
          <button
            class="forget"
            aria-label={t("Remove {name} from the list", { name: name(file.path) })}
            title={t("Remove from the list")}
            onclick={() => session.forgetRecent(file.path)}>×</button
          >
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .recent {
    width: min(420px, 90vw);
    margin-top: 22px;
  }
  header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    padding: 0 8px 4px;
  }
  h2 {
    margin: 0;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  .link {
    color: var(--muted);
    font-size: 12px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    align-items: center;
    border-radius: var(--radius);
  }
  li:hover {
    background: var(--surface-hover);
  }
  .open {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    padding: 6px 8px;
    text-align: left;
  }
  .name,
  .where {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    color: var(--text);
  }
  .where {
    font-size: 11px;
    color: var(--muted);
  }
  .forget {
    width: 28px;
    height: 28px;
    color: var(--muted);
    opacity: 0;
  }
  li:hover .forget,
  .forget:focus-visible {
    opacity: 1;
  }
</style>
