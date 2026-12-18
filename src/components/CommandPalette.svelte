<script lang="ts" module>
  export interface Command {
    id: string;
    group: string;
    label: string;
    /** Keyboard shortcut, shown on the right. */
    keys?: string;
    enabled?: boolean;
    run: () => unknown;
  }
</script>

<script lang="ts">
  import { onMount, tick } from "svelte";
  import { t } from "../lib/i18n.svelte";

  let { commands, onClose }: { commands: Command[]; onClose: () => void } = $props();

  let query = $state("");
  let active = $state(0);
  let field: HTMLInputElement;
  let list: HTMLUListElement;

  /** Every word of the query must start a word of the label or group, or
   * appear in it. Prefix matches rank first. Labels come translated; groups
   * are translated here, as shown. */
  const shown = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const usable = commands.filter((c) => c.enabled !== false);
    if (!words.length) return usable;
    return usable
      .map((c) => {
        const hay = `${c.label} ${t(c.group)}`.toLowerCase();
        let score = 0;
        for (const w of words) {
          if (new RegExp(`(^|[^a-z0-9])${w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`).test(hay)) score += 2;
          else if (hay.includes(w)) score += 1;
          else return null;
        }
        return { c, score };
      })
      .filter((x): x is { c: Command; score: number } => x !== null)
      .sort((a, b) => b.score - a.score)
      .map((x) => x.c);
  });

  $effect(() => {
    void query;
    active = 0;
  });

  onMount(() => field.focus());

  function run(c: Command | undefined) {
    if (!c) return;
    onClose();
    void tick().then(() => c.run());
  }

  function onKeydown(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = shown.length;
      if (!n) return;
      active = (active + (e.key === "ArrowDown" ? 1 : n - 1)) % n;
      void tick().then(() => list?.querySelector(".active")?.scrollIntoView({ block: "nearest" }));
    } else if (e.key === "Enter") {
      e.preventDefault();
      run(shown[active]);
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={onClose}>
  <div class="palette" role="dialog" aria-label={t("Commands")} tabindex="-1" onclick={(e) => e.stopPropagation()}>
    <input
      bind:this={field}
      bind:value={query}
      placeholder={t("Type a command…")}
      aria-label={t("Command")}
      role="combobox"
      aria-expanded="true"
      aria-controls="palette-list"
      aria-activedescendant={shown[active] ? `cmd-${shown[active]!.id}` : undefined}
      onkeydown={onKeydown}
    />
    <ul id="palette-list" role="listbox" bind:this={list}>
      {#each shown as c, i (c.id)}
        <li
          id="cmd-{c.id}"
          role="option"
          aria-selected={i === active}
          class:active={i === active}
          onpointermove={() => (active = i)}
          onclick={() => run(c)}
        >
          <span class="group">{t(c.group)}</span>
          <span class="label">{c.label}</span>
          {#if c.keys}<kbd>{c.keys}</kbd>{/if}
        </li>
      {:else}
        <li class="none">{t("No matching command")}</li>
      {/each}
    </ul>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 50;
    background: rgb(0 0 0 / 0.18);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 12vh;
  }
  .palette {
    width: min(560px, 90vw);
    max-height: 60vh;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 10px;
    box-shadow: 0 18px 50px rgb(0 0 0 / 0.25);
    overflow: hidden;
  }
  input {
    border: none;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    padding: 12px 14px;
    font-size: 15px;
    background: transparent;
    outline: none;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 6px;
    overflow: auto;
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border-radius: 6px;
    cursor: default;
  }
  li.active {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .group {
    width: 52px;
    flex: none;
    font-size: 11px;
    color: var(--muted);
  }
  .label {
    flex: 1;
  }
  kbd {
    font: inherit;
    font-size: 12px;
    color: var(--muted);
  }
  .none {
    color: var(--muted);
  }
</style>
