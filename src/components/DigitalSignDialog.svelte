<script lang="ts">
  // Sign with a digital ID: a certificate-based signature (PAdES) saved in a
  // signed copy, which then opens in its own tab.
  import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";
  import { editApi, errorMessage, type IdSummary, type ViewRect } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { session } from "../lib/stores.svelte";
  import { viewer } from "../lib/viewer.svelte";
  import { dateTime, t } from "../lib/i18n.svelte";

  let { onClose }: { onClose: () => void } = $props();

  type Place = "bottom-right" | "bottom-left" | "top-right" | "top-left" | "invisible";
  const page = viewer.currentPage;
  let idPath = $state<string | null>(null);
  let password = $state("");
  let summary = $state<IdSummary | null>(null);
  let creating = $state(false);
  let name = $state("");
  let email = $state("");
  let newPassword = $state("");
  let confirm = $state("");
  let place = $state<Place>("bottom-right");
  let reason = $state("");
  let location = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);

  const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;
  const day = (iso: string) => dateTime(iso, false);

  onMount(async () => {
    idPath = await editApi.digitalIdLast().catch(() => null);
    name = (await editApi.userName().catch(() => null)) ?? "";
  });

  async function choose() {
    const picked = await openDialog({ filters: [{ name: t("Digital ID"), extensions: ["p12", "pfx"] }] });
    if (typeof picked !== "string") return;
    idPath = picked;
    summary = null;
    error = null;
  }

  async function check(): Promise<boolean> {
    if (!idPath || !password) return false;
    try {
      summary = await editApi.digitalIdInfo(idPath, password);
      error = null;
      return true;
    } catch (err) {
      summary = null;
      error = errorMessage(err);
      return false;
    }
  }

  async function create() {
    if (!name.trim()) return void (error = t("Enter your name."));
    if (newPassword.length < 6) return void (error = t("Use a password of at least 6 characters."));
    if (newPassword !== confirm) return void (error = t("The passwords don't match."));
    let path = await saveDialog({
      defaultPath: `${name.trim()}.p12`,
      filters: [{ name: t("Digital ID"), extensions: ["p12"] }],
    });
    if (!path) return;
    if (!/\.(p12|pfx)$/i.test(path)) path += ".p12";
    busy = true;
    error = null;
    try {
      summary = await editApi.digitalIdCreate(path, name.trim(), email.trim() || null, newPassword);
      idPath = path;
      password = newPassword;
      creating = false;
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  /** The signature's box on the page as shown, in a corner. */
  function rect(): ViewRect | null {
    if (place === "invisible") return null;
    const size = viewer.doc?.pages[page] ?? { width: 612, height: 792 };
    const width = Math.min(220, size.width - 40);
    const height = Math.min(64, size.height - 40);
    const margin = Math.min(36, (size.width - width) / 2, (size.height - height) / 2);
    const x = place.endsWith("right") ? size.width - margin - width : margin;
    const y = place.startsWith("bottom") ? size.height - margin - height : margin;
    return { x, y, width, height };
  }

  async function sign() {
    const doc = session.doc;
    if (!doc || !idPath) return;
    if (!summary && !(await check())) {
      error ??= t("Enter the digital ID's password.");
      return;
    }
    const stem = (doc.fileName ?? "Document.pdf").replace(/\.pdf$/i, "");
    const dir = doc.path ? doc.path.slice(0, doc.path.length - fileName(doc.path).length) : "";
    let out = await saveDialog({ defaultPath: `${dir}${stem}-signed.pdf`, filters: [{ name: "PDF", extensions: ["pdf"] }] });
    if (!out) return;
    if (!/\.pdf$/i.test(out)) out += ".pdf";
    if (out === doc.path) {
      error = t("Choose another name: the signed copy can't replace the open file.");
      return;
    }
    busy = true;
    error = null;
    await editor.settle();
    try {
      const options = {
        page,
        rect: rect(),
        reason: reason.trim() || null,
        location: location.trim() || null,
        contact: null,
        labels: { signedBy: t("Digitally signed by {name}"), date: t("Date: {date}"), reason: t("Reason: {reason}") },
      };
      await editApi.signDocument(doc.id, idPath, password, options, out);
      onClose();
      await session.openPath(out);
      editor.notice = summary?.name
        ? t("Signed as {name}. The signed copy is open in its own tab.", { name: summary.name })
        : t("Signed. The signed copy is open in its own tab.");
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !busy && onClose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && !busy && onClose()}>
  <div class="sheet" role="dialog" aria-modal="true" aria-label={t("Sign with Digital ID")} tabindex="-1">
    <h1>{t("Sign with Digital ID")}</h1>
    <p class="lede">{t("A certificate signature shows who signed and proves the document hasn't changed since.")}</p>

    {#if creating}
      <h2>{t("New digital ID")}</h2>
      <label class="field">{t("Name")} <input bind:value={name} autocomplete="name" /></label>
      <label class="field">{t("Email")} <span class="muted">{t("(optional)")}</span> <input bind:value={email} type="email" /></label>
      <label class="field">{t("Password")} <input bind:value={newPassword} type="password" autocomplete="new-password" /></label>
      <label class="field">{t("Confirm password")} <input bind:value={confirm} type="password" autocomplete="new-password" /></label>
      <p class="muted small">
        {t("A self-signed ID: others see your signatures as valid once they choose to trust it. Keep the file and its password safe; anyone with both can sign as you.")}
      </p>
    {:else}
      <div class="id">
        <div class="id-text">
          {#if summary}
            <strong>{summary.name}</strong>
            <span class="muted small">
              {summary.selfSigned ? t("Self-signed") : t("Issued by {issuer}", { issuer: summary.issuer })} · {t("valid until {date}", { date: day(summary.validUntil) })}
            </span>
          {:else if idPath}
            <strong>{fileName(idPath)}</strong>
          {:else}
            <span class="muted">{t("No digital ID chosen")}</span>
          {/if}
        </div>
        <button onclick={choose} disabled={busy}>{t("Choose…")}</button>
        <button onclick={() => ((creating = true), (error = null))} disabled={busy}>{t("Create…")}</button>
      </div>
      {#if idPath}
        <label class="field">
          {t("Password")}
          <input
            bind:value={password}
            type="password"
            autocomplete="current-password"
            onchange={check}
            oninput={() => (summary = null)}
            onkeydown={(e) => e.key === "Enter" && check()}
          />
        </label>
      {/if}

      <label class="field">
        {t("Appearance")}
        <select bind:value={place}>
          <option value="bottom-right">{t("Visible, bottom right of page {n}", { n: page + 1 })}</option>
          <option value="bottom-left">{t("Visible, bottom left of page {n}", { n: page + 1 })}</option>
          <option value="top-right">{t("Visible, top right of page {n}", { n: page + 1 })}</option>
          <option value="top-left">{t("Visible, top left of page {n}", { n: page + 1 })}</option>
          <option value="invisible">{t("Invisible")}</option>
        </select>
      </label>
      <label class="field">{t("Reason")} <span class="muted">{t("(optional)")}</span> <input bind:value={reason} placeholder={t("I approve this document")} /></label>
      <label class="field">{t("Location")} <span class="muted">{t("(optional)")}</span> <input bind:value={location} /></label>
      <p class="muted small">{t("Signing saves a signed copy. Changes you save to it later are added after the signature, which stays valid.")}</p>
    {/if}

    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <div class="actions">
      {#if creating}
        <button onclick={() => ((creating = false), (error = null))} disabled={busy}>{t("Back")}</button>
        <button class="primary" onclick={create} disabled={busy}>{busy ? t("Creating…") : t("Create and Save…")}</button>
      {:else}
        <button onclick={onClose} disabled={busy}>{t("Cancel")}</button>
        <button class="primary" onclick={sign} disabled={busy || !idPath || !password}>{busy ? t("Signing…") : t("Sign and Save…")}</button>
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
    width: min(480px, 100%);
    max-height: 100%;
    overflow: auto;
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
  h2 {
    margin: 0 0 8px;
    font-size: 14px;
    font-weight: 600;
  }
  .lede,
  .muted {
    color: var(--muted);
  }
  .lede {
    margin: 0 0 16px;
  }
  .small {
    font-size: 12px;
  }
  .id {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 10px 12px;
    margin-bottom: 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
  }
  .id-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0 0 10px;
  }
  .field input,
  .field select {
    padding: 5px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--canvas);
    color: var(--text);
    font: inherit;
  }
  .error {
    color: var(--danger);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
</style>
