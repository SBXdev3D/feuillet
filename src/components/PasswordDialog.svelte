<script lang="ts">
  import { session, type PasswordPrompt } from "../lib/stores.svelte";
  import { t } from "../lib/i18n.svelte";

  let { prompt }: { prompt: PasswordPrompt } = $props();

  let password = $state("");
  let input: HTMLInputElement | undefined = $state();

  $effect(() => {
    // Refocus and clear after each wrong attempt.
    void prompt.retry;
    password = "";
    input?.focus();
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (password) session.openPath(prompt.path, password);
  }

  function cancel() {
    session.password = null;
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && cancel()} />

<div class="scrim" role="dialog" aria-modal="true" aria-labelledby="pw-title">
  <form class="dialog" aria-labelledby="pw-title" onsubmit={submit}>
    <h2 id="pw-title">{t("“{name}” is protected", { name: prompt.fileName })}</h2>
    <p>{t("Enter the password to open it.")}</p>
    <input
      bind:this={input}
      bind:value={password}
      type="password"
      autocomplete="off"
      aria-label={t("Password")}
      aria-invalid={prompt.retry}
    />
    {#if prompt.retry}<p class="wrong" role="alert">{t("That password is not correct.")}</p>{/if}
    <div class="actions">
      <button type="button" onclick={cancel}>{t("Cancel")}</button>
      <button type="submit" class="primary" disabled={!password || session.busy}>{t("Open")}</button>
    </div>
  </form>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.18);
    z-index: 10;
  }
  .dialog {
    width: 340px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 20px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 6px;
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.18);
  }
  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
    color: var(--muted);
  }
  .wrong {
    color: var(--danger);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 6px;
  }
</style>
