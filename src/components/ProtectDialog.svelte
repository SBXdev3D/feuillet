<script lang="ts">
  // Password Protection: a password to open the file, limits on printing,
  // copying and changes (AES-256), or no protection. Applied when saving.
  import { onMount } from "svelte";
  import { type Security, errorMessage, securityApi } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { t } from "../lib/i18n.svelte";

  let { doc, onClose }: { doc: number; onClose: () => void } = $props();

  let now = $state<Security | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);

  let wantOpen = $state(false);
  let open = $state("");
  let openAgain = $state("");
  let wantLimits = $state(false);
  let perms = $state("");
  let permsAgain = $state("");
  let allowPrint = $state(true);
  let allowCopy = $state(true);
  let allowChanges = $state(true);
  let unlockWith = $state("");

  onMount(async () => {
    try {
      await editor.settle();
      now = await securityApi.security(doc);
      wantOpen = now.openPassword;
      const a = now.allowed;
      wantLimits = now.encrypted && !(a.print && a.copy && a.changes);
      allowPrint = a.print;
      allowCopy = a.copy;
      allowChanges = a.changes;
    } catch (err) {
      error = errorMessage(err);
    }
  });

  const summary = $derived.by(() => {
    if (!now) return "";
    if (!now.encrypted) return t("This document is not protected.");
    const parts = [now.openPassword ? t("A password is needed to open it.") : t("Anyone can open it.")];
    const limits = [
      !now.allowed.print && t("printing"),
      !now.allowed.copy && t("copying"),
      !now.allowed.changes && t("changes"),
    ].filter(Boolean);
    if (limits.length) parts.push(t("Not allowed: {list}.", { list: limits.join(", ") }));
    return `${t("Protected ({method}).", { method: now.method ?? "?" })} ${parts.join(" ")}`;
  });

  /** Why Protect can't go ahead yet, or "". */
  const problem = $derived.by(() => {
    if (!wantOpen && !wantLimits) return t("Choose a password to open the file, or limits.");
    if (wantOpen && !open) return t("Type the password to open the file.");
    if (wantOpen && open !== openAgain) return t("The two open passwords don't match.");
    if (wantLimits && !perms) return t("Type the permissions password.");
    if (wantLimits && perms !== permsAgain) return t("The two permissions passwords don't match.");
    if (wantLimits && wantOpen && perms === open) return t("The permissions password must differ from the open password.");
    if (wantLimits && allowPrint && allowCopy && allowChanges) return t("Untick at least one thing to limit.");
    const long = (s: string) => new TextEncoder().encode(s).length > 127;
    if ((wantOpen && long(open)) || (wantLimits && long(perms))) return t("Passwords can be at most 127 bytes long.");
    return "";
  });

  async function unlock() {
    busy = true;
    error = null;
    try {
      now = await securityApi.unlock(doc, unlockWith);
      unlockWith = "";
    } catch (err) {
      error = errorMessage(err);
    }
    busy = false;
  }

  async function apply(remove: boolean) {
    busy = true;
    await editor.run(async (id) => {
      const state = await securityApi.setProtection(
        id,
        remove
          ? { kind: "remove" }
          : {
              kind: "set",
              openPassword: wantOpen ? open : null,
              permissionsPassword: wantLimits ? perms : null,
              allowPrint: !wantLimits || allowPrint,
              allowCopy: !wantLimits || allowCopy,
              allowChanges: !wantLimits || allowChanges,
            },
      );
      await editor.apply(state);
      editor.notice = remove
        ? t("Protection will be removed when you save.")
        : t("Protection will be added when you save. Keep the passwords safe: they can't be recovered.");
    });
    busy = false;
    if (!editor.error) onClose();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label={t("Password Protection")} tabindex="-1">
    <h1>{t("Password Protection")}</h1>
    {#if now}
      <p class="lede">{summary}{#if now.pending}{" "}{t("(Not saved yet.)")}{/if}</p>
    {/if}

    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}

    {#if !now}
      {#if !error}<p class="lede">{t("Looking…")}</p>{/if}
      <div class="actions"><button onclick={onClose}>{t("Close")}</button></div>
    {:else if now.signed}
      <p class="lede">{t("This document is digitally signed. Changing its protection would break the signatures.")}</p>
      <div class="actions"><button onclick={onClose}>{t("Close")}</button></div>
    {:else if !now.canChange}
      <p class="lede">{t("Its owner limited what can be done with it. Type the permissions password to change its protection.")}</p>
      <form
        class="row"
        onsubmit={(e) => {
          e.preventDefault();
          void unlock();
        }}
      >
        <input type="password" bind:value={unlockWith} aria-label={t("Permissions password")} placeholder={t("Permissions password")} />
        <button class="primary" disabled={!unlockWith || busy}>{t("Unlock")}</button>
      </form>
      <div class="actions"><button onclick={onClose}>{t("Cancel")}</button></div>
    {:else}
      <section>
        <label class="check"><input type="checkbox" bind:checked={wantOpen} /> <span>{t("Require a password to open")}</span></label>
        {#if wantOpen}
          <div class="fields">
            <input type="password" bind:value={open} aria-label={t("Open password")} placeholder={t("Password")} autocomplete="new-password" />
            <input type="password" bind:value={openAgain} aria-label={t("Open password again")} placeholder={t("Again")} autocomplete="new-password" />
          </div>
        {/if}
      </section>
      <section>
        <label class="check"><input type="checkbox" bind:checked={wantLimits} /> <span>{t("Limit printing, copying and changes")}</span></label>
        {#if wantLimits}
          <div class="fields">
            <input type="password" bind:value={perms} aria-label={t("Permissions password")} placeholder={t("Permissions password")} autocomplete="new-password" />
            <input type="password" bind:value={permsAgain} aria-label={t("Permissions password again")} placeholder={t("Again")} autocomplete="new-password" />
          </div>
          <div class="allow">
            <label><input type="checkbox" bind:checked={allowPrint} /> {t("Allow printing")}</label>
            <label><input type="checkbox" bind:checked={allowCopy} /> {t("Allow copying text and images")}</label>
            <label><input type="checkbox" bind:checked={allowChanges} /> {t("Allow changes, comments and form filling")}</label>
          </div>
          <p class="note">{t("Most apps respect these limits, but they can't stop someone determined. Only the open password keeps the content secret.")}</p>
        {/if}
      </section>
      <p class="note">{t("Encrypted with AES-256 when you save.")}{#if problem}{" "}<span class="problem">{problem}</span>{/if}</p>
      <div class="actions">
        {#if now.encrypted}
          <button class="left" disabled={busy} onclick={() => apply(true)}>{t("Remove Protection")}</button>
        {/if}
        <button onclick={onClose}>{t("Cancel")}</button>
        <button class="primary" disabled={!!problem || busy} onclick={() => apply(false)}>{t("Protect")}</button>
      </div>
    {/if}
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
    width: min(500px, 100%);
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
  section {
    padding: 12px 0;
    border-top: 1px solid var(--line);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
  }
  .fields {
    display: flex;
    gap: 8px;
    margin: 10px 0 0 24px;
  }
  .fields input {
    flex: 1;
    min-width: 0;
  }
  .allow {
    display: grid;
    gap: 6px;
    margin: 10px 0 0 24px;
  }
  .allow label {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .note {
    margin: 8px 0 0;
    color: var(--muted);
    font-size: 12px;
  }
  section .note {
    margin-left: 24px;
  }
  .problem {
    color: var(--text);
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .row input {
    flex: 1;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 22px;
  }
  .left {
    margin-right: auto;
  }
</style>
