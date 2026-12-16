<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { api } from "./lib/api";
  import { session } from "./lib/stores.svelte";
  import { isMac, modKey } from "./lib/format";
  import Toolbar from "./components/Toolbar.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import DocumentInfo from "./components/DocumentInfo.svelte";
  import PasswordDialog from "./components/PasswordDialog.svelte";

  let sidebarOpen = $state(true);
  let dragging = $state(false);

  const isPdf = (path: string) => path.toLowerCase().endsWith(".pdf");

  onMount(() => {
    // Files passed by "Open with" or on the command line.
    api
      .launchFiles()
      .then((paths) => {
        if (paths[0]) void session.openPath(paths[0]);
      })
      .catch(() => {});

    // Drop a PDF anywhere on the window.
    const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "enter") dragging = payload.paths.some(isPdf);
      else if (payload.type === "leave") dragging = false;
      else if (payload.type === "drop") {
        dragging = false;
        const pdf = payload.paths.find(isPdf);
        if (pdf) session.openPath(pdf);
      }
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  });

  function onKeydown(event: KeyboardEvent) {
    const mod = isMac ? event.metaKey : event.ctrlKey;
    if (mod && !event.shiftKey && !event.altKey && event.key.toLowerCase() === "o") {
      event.preventDefault();
      session.chooseFile();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="app">
  <Toolbar bind:sidebarOpen />

  {#if session.error}
    <div class="banner" role="alert">
      <span>{session.error}</span>
      <button onclick={() => (session.error = null)} aria-label="Dismiss">Dismiss</button>
    </div>
  {/if}

  <div class="main">
    {#if session.doc && sidebarOpen}
      <Sidebar />
    {/if}

    <main class="canvas">
      {#if session.doc}
        <DocumentInfo doc={session.doc} />
      {:else}
        <div class="empty">
          <svg viewBox="0 0 48 56" width="40" height="46" aria-hidden="true">
            <path d="M6 1.5h24l16.5 16.5v34a2.5 2.5 0 0 1-2.5 2.5H6A2.5 2.5 0 0 1 3.5 52V4A2.5 2.5 0 0 1 6 1.5z" fill="none" stroke="currentColor" />
            <path d="M30 1.5V16a2 2 0 0 0 2 2h14.5" fill="none" stroke="currentColor" />
          </svg>
          <p>Drop a PDF here, or</p>
          <button class="primary" onclick={() => session.chooseFile()} disabled={session.busy}>Open a PDF…</button>
          <kbd>{modKey}O</kbd>
        </div>
      {/if}
    </main>
  </div>

  {#if dragging}
    <div class="drop" aria-hidden="true"><span>Drop to open</span></div>
  {/if}

  {#if session.password}
    <PasswordDialog prompt={session.password} />
  {/if}
</div>

<style>
  .app {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  .main {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .canvas {
    flex: 1;
    overflow: auto;
    padding: 0 16px;
  }
  .empty {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: var(--muted);
  }
  .empty p {
    margin: 6px 0 0;
  }
  .banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 8px 6px 14px;
    background: var(--surface);
    border-bottom: 1px solid var(--line);
    color: var(--danger);
  }
  .banner button {
    color: var(--muted);
  }
  .drop {
    position: fixed;
    inset: 8px;
    display: grid;
    place-items: center;
    border: 2px dashed var(--accent);
    border-radius: 8px;
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
    pointer-events: none;
  }
</style>
