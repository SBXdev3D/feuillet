<script lang="ts">
  import { onMount, tick } from "svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { api } from "./lib/api";
  import { session } from "./lib/stores.svelte";
  import { viewer } from "./lib/viewer.svelte";
  import { isMac, modKey } from "./lib/format";
  import Toolbar from "./components/Toolbar.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import Viewer from "./components/Viewer.svelte";
  import SearchBar from "./components/SearchBar.svelte";
  import DocumentInfo from "./components/DocumentInfo.svelte";
  import PasswordDialog from "./components/PasswordDialog.svelte";

  let sidebarOpen = $state(true);
  let dragging = $state(false);
  let infoOpen = $state(false);
  let searchBar: SearchBar | undefined = $state();

  $effect(() => {
    viewer.setDoc(session.doc);
    if (!session.doc) infoOpen = false;
  });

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
        if (pdf) void session.openPath(pdf);
      }
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  });

  async function openSearch() {
    viewer.openSearch();
    await tick();
    searchBar?.focus();
  }

  function onKeydown(event: KeyboardEvent) {
    const mod = isMac ? event.metaKey : event.ctrlKey;
    if (!mod || event.altKey) return;
    const key = event.key.toLowerCase();

    if (key === "o" && !event.shiftKey) {
      event.preventDefault();
      void session.chooseFile();
      return;
    }
    if (!session.doc) return;
    if (key === "f" && !event.shiftKey) {
      event.preventDefault();
      void openSearch();
    } else if (key === "=" || key === "+") {
      event.preventDefault();
      viewer.zoomStep(1);
    } else if (key === "-" || key === "_") {
      event.preventDefault();
      viewer.zoomStep(-1);
    } else if (key === "0") {
      event.preventDefault();
      viewer.setZoom(1);
    } else if (key === "9") {
      event.preventDefault();
      viewer.setMode("fit-width");
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="app">
  <Toolbar bind:sidebarOpen onInfo={() => (infoOpen = true)} />

  {#if viewer.doc && viewer.search.open}
    <SearchBar bind:this={searchBar} />
  {/if}

  {#if session.error}
    <div class="banner" role="alert">
      <span>{session.error}</span>
      <button onclick={() => (session.error = null)} aria-label="Dismiss">Dismiss</button>
    </div>
  {/if}

  <div class="main">
    {#if session.doc && viewer.doc}
      {#if sidebarOpen}
        <Sidebar />
      {/if}
      {#key viewer.doc.id}
        <Viewer />
      {/key}
    {:else if !session.doc}
      <div class="empty">
        <svg viewBox="0 0 48 56" width="40" height="46" aria-hidden="true">
          <path
            d="M6 1.5h24l16.5 16.5v34a2.5 2.5 0 0 1-2.5 2.5H6A2.5 2.5 0 0 1 3.5 52V4A2.5 2.5 0 0 1 6 1.5z"
            fill="none"
            stroke="currentColor"
          />
          <path d="M30 1.5V16a2 2 0 0 0 2 2h14.5" fill="none" stroke="currentColor" />
        </svg>
        <p>Drop a PDF here, or</p>
        <button class="primary" onclick={() => session.chooseFile()} disabled={session.busy}>Open a PDF…</button>
        <kbd>{modKey}O</kbd>
      </div>
    {/if}
  </div>

  {#if dragging}
    <div class="drop" aria-hidden="true"><span>Drop to open</span></div>
  {/if}

  {#if infoOpen && session.doc}
    <DocumentInfo doc={session.doc} onClose={() => (infoOpen = false)} />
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
  .empty {
    flex: 1;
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
