<script lang="ts">
  import { onMount, tick } from "svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { listen } from "@tauri-apps/api/event";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { api, editApi } from "./lib/api";
  import { session, setTitle } from "./lib/stores.svelte";
  import { viewer } from "./lib/viewer.svelte";
  import { TOOL_LABELS, editor, type Tool } from "./lib/editor.svelte";
  import { forms, pages } from "./lib/pages.svelte";
  import { content } from "./lib/content.svelte";
  import { isMac, modKey } from "./lib/format";
  import Toolbar from "./components/Toolbar.svelte";
  import ContextBar from "./components/ContextBar.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import Viewer from "./components/Viewer.svelte";
  import SearchBar from "./components/SearchBar.svelte";
  import DocumentInfo from "./components/DocumentInfo.svelte";
  import PasswordDialog from "./components/PasswordDialog.svelte";
  import CommandPalette, { type Command } from "./components/CommandPalette.svelte";
  import RecentFiles from "./components/RecentFiles.svelte";
  import RedactFinder from "./components/RedactFinder.svelte";
  import SanitizeDialog from "./components/SanitizeDialog.svelte";
  import PageMarksDialog from "./components/PageMarksDialog.svelte";
  import CompressDialog from "./components/CompressDialog.svelte";
  import SplitDialog from "./components/SplitDialog.svelte";
  import SignatureDialog from "./components/SignatureDialog.svelte";
  import PrintDialog from "./components/PrintDialog.svelte";
  import OcrDialog from "./components/OcrDialog.svelte";
  import DigitalSignDialog from "./components/DigitalSignDialog.svelte";
  import PdfaDialog from "./components/PdfaDialog.svelte";
  import SignaturesBar from "./components/SignaturesBar.svelte";
  import CompareBar from "./components/CompareBar.svelte";
  import { compare } from "./lib/compare.svelte";
  import { announcer, contrast } from "./lib/a11y.svelte";
  import TabBar from "./components/TabBar.svelte";
  import ComparePane from "./components/ComparePane.svelte";
  import { finder } from "./lib/finder.svelte";

  let sidebarOpen = $state(true);
  let dragging = $state(false);
  let infoOpen = $state(false);
  let sanitizeOpen = $state(false);
  let marksOpen = $state(false);
  let compressOpen = $state(false);
  let printOpen = $state(false);
  let ocrOpen = $state(false);
  let digitalSignOpen = $state(false);
  let pdfaOpen = $state(false);
  let splitOpen = $state(false);
  let searchBar: SearchBar | undefined = $state();
  let paletteOpen = $state(false);

  // Switching tools drops the content selection.
  $effect(() => {
    void editor.tool;
    content.selected = null;
    content.editing = null;
  });

  // Form fields follow every edit, undo and redo.
  $effect(() => {
    const doc = session.doc?.id ?? -1;
    void forms.load(doc, editor.version);
  });

  $effect(() => {
    viewer.setDoc(session.doc);
    if (!session.doc) infoOpen = sanitizeOpen = marksOpen = compressOpen = splitOpen = printOpen = ocrOpen = digitalSignOpen = pdfaOpen = false;
  });

  // Find and Redact belongs to the open document.
  $effect(() => {
    void session.doc?.id;
    finder.close();
  });

  $effect(() => {
    void setTitle(session.doc?.fileName ?? null, session.dirty);
  });

  const isPdf = (path: string) => path.toLowerCase().endsWith(".pdf");

  /** Opens the PDFs the system sent, each in a tab: on the command line,
   * through "Open With", a double-click, or a second launch. */
  async function openLaunchFiles() {
    try {
      const paths = await api.launchFiles();
      for (const path of paths) await session.openPath(path);
    } catch (err) {
      console.warn("launch files failed", err);
    }
  }

  onMount(() => {
    contrast.start();
    void session.loadRecent();
    void editor.initAuthor();
    const stopOpen = listen("feuillet://open-files", () => void openLaunchFiles());
    void openLaunchFiles();

    // Drop a PDF anywhere on the window.
    const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "enter") dragging = payload.paths.some(isPdf);
      else if (payload.type === "leave") dragging = false;
      else if (payload.type === "drop") {
        dragging = false;
        void (async () => {
          for (const pdf of payload.paths.filter(isPdf)) await session.openPath(pdf);
        })();
      }
    });
    // Closing the window, or quitting, with unsaved changes asks first. The
    // document is closed before the window goes, so quitting never asks twice.
    const win = getCurrentWindow();
    const stopClose = win.onCloseRequested(async (event) => {
      if (!(await session.confirmCloseAll())) event.preventDefault();
      else await session.closeAll();
    });
    const stopQuit = listen("feuillet://quit-requested", async () => {
      if (await session.confirmCloseAll()) {
        await session.closeAll();
        await win.destroy();
      }
    });

    return () => {
      void unlisten.then((stop) => stop());
      void stopClose.then((stop) => stop());
      void stopQuit.then((stop) => stop());
      void stopOpen.then((stop) => stop());
    };
  });

  async function openSearch() {
    viewer.openSearch();
    await tick();
    searchBar?.focus();
  }

  /** Whether the user is typing in a field, where keys belong to the field. */
  function typing(event: KeyboardEvent): boolean {
    const el = event.target as HTMLElement | null;
    return !!el?.closest?.("input, textarea, select, [contenteditable='true']");
  }

  const toolKeys: Record<string, () => void> = {
    v: () => editor.setTool("select"),
    h: () => editor.setTool(editor.lastMarkup),
    d: () => editor.setTool(editor.lastDraw),
    t: () => editor.setTool("text"),
    n: () => editor.setTool("note"),
    e: () => editor.setTool("edit"),
    i: () => editor.setTool("image"),
    r: () => editor.setTool(editor.lastRedact),
    g: () => editor.setTool(editor.lastSign),
    l: () => editor.setTool("link"),
    f: () => editor.setTool("fields"),
  };

  const shift = isMac ? "⇧" : "Shift+";
  const toolKey: Partial<Record<Tool, string>> = { select: "V", text: "T", note: "N", edit: "E", image: "I", link: "L", fields: "F" };

  /** Every action, for the command palette. */
  function commands(): Command[] {
    const doc = !!session.doc;
    const state = editor.docState;
    const tools = (Object.keys(TOOL_LABELS) as Tool[]).map((t) => ({
      id: `tool-${t}`,
      group: "Tool",
      label: TOOL_LABELS[t],
      keys: toolKey[t],
      enabled: doc,
      run: () => editor.setTool(t),
    }));
    return [
      { id: "open", group: "File", label: "Open…", keys: `${modKey}O`, run: () => session.chooseFile() },
      ...session.tabs
        .filter((t) => t.doc.id !== session.doc?.id)
        .map((t) => ({
          id: `tab:${t.doc.id}`,
          group: "Tabs",
          label: t.doc.fileName ?? "Untitled",
          run: () => session.activate(t.doc.id),
        })),
      { id: "next-tab", group: "Tabs", label: "Next Tab", keys: isMac ? "⇧⌘]" : "Ctrl+Tab", enabled: session.tabs.length > 1, run: () => session.cycle(1) },
      { id: "prev-tab", group: "Tabs", label: "Previous Tab", keys: isMac ? "⇧⌘[" : "Ctrl+Shift+Tab", enabled: session.tabs.length > 1, run: () => session.cycle(-1) },
      {
        id: "high-contrast",
        group: "View",
        label: contrast.on ? "Turn High Contrast Off" : "Turn High Contrast On",
        run: () => contrast.toggle(),
      },
      {
        id: "side-by-side",
        group: "Tabs",
        label: session.beside === null ? "Show Side by Side" : "Hide Side by Side",
        enabled: session.tabs.length > 1,
        run: () => session.showBeside(session.beside === null ? (session.tabs.find((t) => t.doc.id !== session.doc?.id)?.doc.id ?? null) : null),
      },
      ...session.recent
        .filter((r) => !session.tabs.some((t) => t.doc.path === r.path))
        .map((r) => ({
          id: `recent:${r.path}`,
          group: "Open Recent",
          label: r.path.split(/[\\/]/).pop() ?? r.path,
          run: () => session.openPath(r.path),
        })),
      { id: "save", group: "File", label: "Save", keys: `${modKey}S`, enabled: doc, run: () => session.save() },
      { id: "save-as", group: "File", label: "Save As…", keys: `${shift}${modKey}S`, enabled: doc, run: () => session.saveAs() },
      { id: "close", group: "File", label: "Close Tab", enabled: doc, run: () => session.close() },
      { id: "info", group: "File", label: "Document Info", enabled: doc, run: () => (infoOpen = true) },
      {
        id: "sanitize",
        group: "File",
        label: "Remove Hidden Data…",
        enabled: doc,
        run: () => (sanitizeOpen = true),
      },
      { id: "undo", group: "Edit", label: "Undo", keys: `${modKey}Z`, enabled: !!state?.canUndo, run: () => editor.undo() },
      { id: "redo", group: "Edit", label: "Redo", keys: `${shift}${modKey}Z`, enabled: !!state?.canRedo, run: () => editor.redo() },
      { id: "find", group: "Edit", label: "Find", keys: `${modKey}F`, enabled: doc, run: () => openSearch() },
      { id: "find-redact", group: "Edit", label: "Find and Redact…", enabled: doc, run: () => finder.show() },
      {
        id: "redact-image",
        group: "Edit",
        label: editor.redactAsImage ? "Redact by Removing Content" : "Redact as Image",
        enabled: doc,
        run: () => {
          editor.redactAsImage = !editor.redactAsImage;
          editor.setTool("redact");
        },
      },
      ...tools,
      { id: "zoom-in", group: "View", label: "Zoom In", keys: `${modKey}+`, enabled: doc, run: () => viewer.zoomStep(1) },
      { id: "zoom-out", group: "View", label: "Zoom Out", keys: `${modKey}−`, enabled: doc, run: () => viewer.zoomStep(-1) },
      { id: "actual", group: "View", label: "Actual Size", keys: `${modKey}0`, enabled: doc, run: () => viewer.setZoom(1) },
      { id: "fit-width", group: "View", label: "Fit Width", keys: `${modKey}9`, enabled: doc, run: () => viewer.setMode("fit-width") },
      { id: "fit-page", group: "View", label: "Fit Page", enabled: doc, run: () => viewer.setMode("fit-page") },
      { id: "sidebar", group: "View", label: sidebarOpen ? "Hide Sidebar" : "Show Sidebar", enabled: doc, run: () => (sidebarOpen = !sidebarOpen) },
      { id: "first", group: "Go", label: "First Page", enabled: doc, run: () => viewer.goToPage(0) },
      { id: "last", group: "Go", label: "Last Page", enabled: doc, run: () => viewer.goToPage((viewer.doc?.pageCount ?? 1) - 1) },
      { id: "rot-left", group: "Pages", label: "Rotate Left", enabled: doc, run: () => pages.rotate(-90) },
      { id: "rot-right", group: "Pages", label: "Rotate Right", enabled: doc, run: () => pages.rotate(90) },
      { id: "blank", group: "Pages", label: "Insert Blank Page", enabled: doc, run: () => pages.insertBlank() },
      {
        id: "page-marks",
        group: "Pages",
        label: "Headers, Footers & Watermark…",
        enabled: doc,
        run: () => (marksOpen = true),
      },
      { id: "split", group: "Pages", label: "Split into Files…", enabled: doc, run: () => (splitOpen = true) },
      { id: "compress", group: "File", label: "Compress…", enabled: doc, run: () => (compressOpen = true) },
      { id: "print", group: "File", label: "Print…", keys: `${modKey}P`, enabled: doc, run: () => (printOpen = true) },
      { id: "digital-sign", group: "File", label: "Sign with Digital ID…", enabled: doc, run: () => (digitalSignOpen = true) },
      { id: "ocr", group: "File", label: "Recognize Text (OCR)…", enabled: doc, run: () => (ocrOpen = true) },
      { id: "compare", group: "File", label: "Compare Documents…", enabled: doc && !compare.running, run: () => void compare.start() },
      { id: "pdfa", group: "File", label: "PDF/A Archive…", enabled: doc, run: () => (pdfaOpen = true) },
      { id: "flatten", group: "File", label: "Flatten Annotations…", enabled: doc, run: () => void flattenAll() },
      { id: "merge", group: "Pages", label: "Insert Pages from PDF…", enabled: doc, run: () => pages.merge() },
      { id: "extract", group: "Pages", label: "Save Pages as PDF…", enabled: doc, run: () => pages.extract() },
      { id: "delete-pages", group: "Pages", label: "Delete Pages", enabled: doc && (viewer.doc?.pageCount ?? 0) > 1, run: () => pages.remove() },
    ];
  }

  async function flattenAll() {
    const ok = await ask(
      "Annotations, stamps, signatures and form fields become part of the pages, as they print. They can no longer be moved, edited or filled in. Replies and hidden notes are removed. You can undo this until you close the document.",
      { title: "Flatten Annotations?", kind: "warning", okLabel: "Flatten", cancelLabel: "Cancel" },
    );
    if (!ok) return;
    await editor.run(async (doc) => {
      const res = await editApi.flatten(doc, []);
      await editor.apply(res.state);
      editor.notice = res.value
        ? `Flattened ${res.value} ${res.value === 1 ? "page" : "pages"}. Save to keep it.`
        : "There was nothing to flatten.";
    });
  }

  function onKeydown(event: KeyboardEvent) {
    const mod = isMac ? event.metaKey : event.ctrlKey;
    const key = event.key.toLowerCase();

    // Tabs: Ctrl+Tab and Ctrl+Shift+Tab everywhere, ⇧⌘] and ⇧⌘[ on a Mac.
    if (event.ctrlKey && event.key === "Tab") {
      event.preventDefault();
      void session.cycle(event.shiftKey ? -1 : 1);
      return;
    }
    if (isMac && event.metaKey && event.shiftKey && (event.code === "BracketRight" || event.code === "BracketLeft")) {
      event.preventDefault();
      void session.cycle(event.code === "BracketRight" ? 1 : -1);
      return;
    }

    // Single keys: tools, Escape and Delete. Not while typing.
    if (!mod && !event.altKey && session.doc && !typing(event)) {
      if (!event.shiftKey && toolKeys[key]) {
        event.preventDefault();
        toolKeys[key]();
      } else if (event.key === "Escape") {
        if (content.selected || content.editing) {
          content.selected = null;
          content.editing = null;
        } else if (editor.selected) editor.selected = null;
        else if (editor.tool !== "select") editor.setTool("select");
      } else if ((event.key === "Delete" || event.key === "Backspace") && editor.selected) {
        event.preventDefault();
        editor.deleteSelected();
      } else if ((event.key === "Delete" || event.key === "Backspace") && content.selected) {
        event.preventDefault();
        content.deleteSelected();
      }
      return;
    }
    if (!mod || event.altKey) return;

    if (key === "k" && !event.shiftKey) {
      event.preventDefault();
      paletteOpen = !paletteOpen;
      return;
    }

    if (session.doc && !typing(event)) {
      if (key === "z") {
        event.preventDefault();
        if (event.shiftKey) editor.redo();
        else editor.undo();
        return;
      }
      if (key === "y" && !isMac) {
        event.preventDefault();
        editor.redo();
        return;
      }
    }
    if (session.doc && key === "s") {
      event.preventDefault();
      void (event.shiftKey ? session.saveAs() : session.save());
      return;
    }

    if (session.doc && key === "p" && !event.shiftKey) {
      event.preventDefault();
      printOpen = true;
      return;
    }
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

  {#if viewer.doc}
    <ContextBar />
  {/if}

  {#if viewer.doc && viewer.search.open}
    <SearchBar bind:this={searchBar} />
  {/if}

  {#if session.error}
    <div class="banner" role="alert">
      <span>{session.error}</span>
      <button onclick={() => (session.error = null)} aria-label="Dismiss">Dismiss</button>
    </div>
  {/if}
  {#if editor.notice}
    <div class="banner notice" role="status">
      <span>{editor.notice}</span>
      <button onclick={() => (editor.notice = null)} aria-label="Dismiss">Dismiss</button>
    </div>
  {/if}
  {#if editor.error}
    <div class="banner" role="alert">
      <span>{editor.error}</span>
      <button onclick={() => (editor.error = null)} aria-label="Dismiss">Dismiss</button>
    </div>
  {/if}

  {#if session.tabs.length > 1}
    <TabBar />
  {/if}
  <SignaturesBar />
  {#if compare.active}<CompareBar />{/if}
  <div class="main">
    {#if session.doc && viewer.doc}
      {#if sidebarOpen}
        <Sidebar />
      {/if}
      <div class="viewer-area">
        {#key viewer.doc.id}
          <Viewer />
        {/key}
      </div>
      {#if session.beside !== null}
        <ComparePane />
      {/if}
      {#if finder.open}
        <RedactFinder />
      {/if}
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
        <RecentFiles />
      </div>
    {/if}
  </div>

  {#if dragging}
    <div class="drop" aria-hidden="true"><span>Drop to open</span></div>
  {/if}

  {#if editor.signatureDialog}
    <SignatureDialog onClose={() => (editor.signatureDialog = false)} />
  {/if}
  {#if digitalSignOpen && session.doc}
    <DigitalSignDialog onClose={() => (digitalSignOpen = false)} />
  {/if}
  {#if pdfaOpen && session.doc}
    <PdfaDialog onClose={() => (pdfaOpen = false)} />
  {/if}
  {#if ocrOpen && session.doc}
    <OcrDialog onClose={() => (ocrOpen = false)} />
  {/if}
  {#if printOpen && session.doc}
    <PrintDialog onClose={() => (printOpen = false)} />
  {/if}
  {#if compressOpen && session.doc}
    <CompressDialog onClose={() => (compressOpen = false)} />
  {/if}
  {#if splitOpen && session.doc}
    <SplitDialog onClose={() => (splitOpen = false)} />
  {/if}
  {#if marksOpen && session.doc}
    <PageMarksDialog onClose={() => (marksOpen = false)} />
  {/if}
  {#if sanitizeOpen && session.doc}
    <SanitizeDialog doc={session.doc.id} onClose={() => (sanitizeOpen = false)} />
  {/if}
  {#if infoOpen && session.doc}
    <DocumentInfo
      doc={session.doc}
      onClose={() => (infoOpen = false)}
      onSanitize={() => {
        infoOpen = false;
        sanitizeOpen = true;
      }}
    />
  {/if}

  {#if paletteOpen}
    <CommandPalette commands={commands()} onClose={() => (paletteOpen = false)} />
  {/if}

  {#if session.password}
    <PasswordDialog prompt={session.password} />
  {/if}
</div>

<!-- For screen readers: what just happened, and how to work page items with the keyboard. -->
<div class="sr-only" aria-live="polite" aria-atomic="true">{announcer.message}</div>
<p id="annot-keys" class="sr-only">Enter edits its text. Arrow keys move it, Shift with them moves further. Delete removes it.</p>
<p id="object-keys" class="sr-only">Enter edits text. Arrow keys move it, Shift with them moves further. Plus and minus resize an image. Delete removes it.</p>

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
  .viewer-area {
    flex: 1;
    min-width: 0;
    display: flex;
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
  .banner.notice {
    color: var(--text);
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
