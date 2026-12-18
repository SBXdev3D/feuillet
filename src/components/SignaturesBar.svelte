<script lang="ts">
  // Shown when the open file is digitally signed: whether its signatures
  // hold, with the details on demand.
  import { editApi, type SignatureInfo } from "../lib/api";
  import { editor } from "../lib/editor.svelte";
  import { session } from "../lib/stores.svelte";
  import { viewer } from "../lib/viewer.svelte";

  let list = $state<SignatureInfo[]>([]);
  let open = $state(false);
  const docId = $derived(session.doc?.id);
  // Checked again after saving, when the file on disk changes.
  const dirty = $derived(editor.docState?.dirty ?? false);

  $effect(() => {
    const id = docId;
    void dirty;
    if (id === undefined) {
      list = [];
      return;
    }
    let live = true;
    editApi
      .signatures(id)
      .then((l) => live && (list = l))
      .catch(() => live && (list = []));
    return () => {
      live = false;
    };
  });

  const invalid = $derived(list.filter((s) => s.status === "invalid").length);
  const unknown = $derived(list.filter((s) => s.status === "unknown").length);
  const changed = $derived(list.some((s) => s.changedAfter));
  const signers = $derived([...new Set(list.map((s) => s.signer ?? "someone"))]);
  const summary = $derived.by(() => {
    if (invalid) return invalid === 1 ? "A signature is invalid" : `${invalid} signatures are invalid`;
    if (unknown) return unknown === list.length ? "Signed, but the signature can't be checked" : "Some signatures can't be checked";
    const who = signers.length > 2 ? `${signers[0]} and ${signers.length - 1} others` : signers.join(" and ");
    return `Signed by ${who}${changed ? " · changed since signing" : ""}`;
  });
  const tone = $derived(invalid ? "bad" : unknown ? "warn" : "good");

  const when = (iso: string | null) =>
    iso ? new Date(iso).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }) : null;
  const heading = (s: SignatureInfo) =>
    s.status === "valid" ? "Valid signature" : s.status === "invalid" ? "Invalid signature" : "Couldn't check this signature";
</script>

{#if list.length}
  <div class="bar {tone}" role="status">
    <span class="mark" aria-hidden="true">{tone === "good" ? "✓" : tone === "bad" ? "✕" : "!"}</span>
    <span class="text">{summary}</span>
    <button onclick={() => (open = true)}>Details…</button>
  </div>
{/if}

<svelte:window onkeydown={(e) => open && e.key === "Escape" && (open = false)} />

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="scrim" onclick={(e) => e.target === e.currentTarget && (open = false)}>
    <div class="sheet" role="dialog" aria-modal="true" aria-label="Signatures" tabindex="-1">
      <h1>Signatures</h1>
      <ol>
        {#each list as s (s.field)}
          <li class={s.status}>
            <h2>{heading(s)}</h2>
            <p>
              Signed by <strong>{s.signer ?? "an unknown signer"}</strong>
              {#if s.issuer}<span class="muted">({s.selfSigned ? "self-signed" : `certificate from ${s.issuer}`})</span>{/if}
              {#if s.time}<br />on {when(s.time)}{/if}
            </p>
            {#if s.reason || s.location}
              <p class="muted">
                {#if s.reason}Reason: {s.reason}{/if}{#if s.reason && s.location}<br />{/if}{#if s.location}Location: {s.location}{/if}
              </p>
            {/if}
            {#if s.problem}<p class="note">{s.problem[0]!.toUpperCase() + s.problem.slice(1)}.</p>{/if}
            {#if s.status === "valid" && s.changedAfter}
              <p class="note">The document was changed after this signature. The signed version is intact; later changes aren't covered by it.</p>
            {/if}
            {#if s.certificateExpired}<p class="note">The certificate wasn't valid at the signing time.</p>{/if}
            {#if s.page !== null}
              <button
                onclick={() => {
                  viewer.goToPage(s.page!);
                  open = false;
                }}>Go to page {s.page + 1}</button
              >
            {/if}
          </li>
        {/each}
      </ol>
      <p class="muted small">
        Feuillet checks that the signed content is unchanged and that each signature matches its certificate. It doesn't check whether a
        certificate is trusted or has been revoked.
      </p>
      <div class="actions"><button class="primary" onclick={() => (open = false)}>Done</button></div>
    </div>
  </div>
{/if}

<style>
  .bar {
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 6px 14px;
    border-bottom: 1px solid var(--line);
    font-size: 13px;
  }
  .bar.good {
    background: color-mix(in srgb, #2e8b57 10%, var(--surface));
  }
  .bar.warn {
    background: color-mix(in srgb, #d49b00 14%, var(--surface));
  }
  .bar.bad {
    background: color-mix(in srgb, var(--danger) 12%, var(--surface));
  }
  .mark {
    font-weight: 700;
  }
  .good .mark {
    color: #2e8b57;
  }
  .bad .mark {
    color: var(--danger);
  }
  .text {
    flex: 1;
  }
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
    margin: 0 0 12px;
    font-size: 20px;
    font-weight: 600;
  }
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    padding: 12px 0;
    border-top: 1px solid var(--line);
  }
  h2 {
    margin: 0 0 4px;
    font-size: 14px;
  }
  .valid h2 {
    color: #2e8b57;
  }
  .invalid h2 {
    color: var(--danger);
  }
  p {
    margin: 4px 0;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 12px;
  }
  .note {
    padding: 6px 8px;
    border-radius: var(--radius);
    background: var(--canvas);
    font-size: 12px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    margin-top: 14px;
  }
</style>
