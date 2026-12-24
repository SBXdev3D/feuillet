<script lang="ts">
  import { onMount, tick } from "svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { listen } from "@tauri-apps/api/event";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { IMAGE_EXTENSIONS, api, editApi } from "./lib/api";
  import { session, setTitle } from "./lib/stores.svelte";
  import { viewer, type Spreads } from "./lib/viewer.svelte";
  import { TOOL_LABELS, editor, type Tool } from "./lib/editor.svelte";
  import { forms, pages } from "./lib/pages.svelte";
  import { content } from "./lib/content.svelte";
  import { isMac, modKey } from "./lib/format";
  import Toolbar from "./components/Toolbar.svelte";
  import ContextBar from "./components/ContextBar.svelte";
  import Sidebar from "./components/Sidebar.svelte";
  import Viewer from "./components/Viewer.svelte";
  import SearchBar from "./components/SearchBar.svelte";
  import ReadAloudBar from "./components/ReadAloudBar.svelte";
  import CropBar from "./components/CropBar.svelte";
  import { crop } from "./lib/crop.svelte";
  import MeasureBar from "./components/MeasureBar.svelte";
  import { measure } from "./lib/measure.svelte";
  import { speech } from "./lib/speech.svelte";
  import DocumentInfo from "./components/DocumentInfo.svelte";
  import PasswordDialog from "./components/PasswordDialog.svelte";
  import CommandPalette, { type Command } from "./components/CommandPalette.svelte";
  import Presentation from "./components/Presentation.svelte";
  import { presentation } from "./lib/presentation.svelte";
  import RecentFiles from "./components/RecentFiles.svelte";
  import RedactFinder from "./components/RedactFinder.svelte";
  import SanitizeDialog from "./components/SanitizeDialog.svelte";
  import ProtectDialog from "./components/ProtectDialog.svelte";
  import ImagesDialog from "./components/ImagesDialog.svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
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
  import { updates } from "./lib/updates.svelte";
  import { reading, type PageColors } from "./lib/reading.svelte";
  import { compare } from "./lib/compare.svelte";
  import { announcer, contrast } from "./lib/a11y.svelte";
  import { LOCALES, i18n, t, tn } from "./lib/i18n.svelte";
  import TabBar from "./components/TabBar.svelte";
  import ComparePane from "./components/ComparePane.svelte";
  import { finder } from "./lib/finder.svelte";

  let sidebarOpen = $state(true);
  let dragging = $state(false);
  let infoOpen = $state(false);
  let sanitizeOpen = $state(false);
  let protectOpen = $state(false);
  let imagesDialog = $state<{ mode: "new" | "insert"; files: string[] } | null>(null);

  // Scripted runs open the dialog without the file picker.
  if (import.meta.env.DEV)
    window.addEventListener("feuillet-smoke-images", (e) => (imagesDialog = (e as CustomEvent).detail));

  /** Picks images, then opens the dialog that lays them out. */
  async function chooseImages(mode: "new" | "insert") {
    const picked = await openDialog({ multiple: true, directory: false, filters: [{ name: t("Images"), extensions: IMAGE_EXTENSIONS }] });
    const files = Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
    if (files.length) imagesDialog = { mode, files };
  }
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
    if (!session.doc) infoOpen = sanitizeOpen = protectOpen = marksOpen = compressOpen = splitOpen = printOpen = ocrOpen = digitalSignOpen = pdfaOpen = false;
  });

  // Find and Redact and reading aloud belong to the open document.
  $effect(() => {
    void session.doc?.id;
    finder.close();
    speech.stop();
    crop.stop();
    measure.forget();
  });

  // Edits change the words Read Aloud reads.
  $effect(() => {
    void editor.version;
    speech.invalidate();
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
    reading.start();
    viewer.startSpreads();
    void presentation.start();
    speech.start();
    updates.start();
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
    const tools = (Object.keys(TOOL_LABELS) as Tool[]).map((tool) => ({
      id: `tool-${tool}`,
      group: "Tool",
      label: t(TOOL_LABELS[tool]),
      keys: toolKey[tool],
      enabled: doc,
      run: () => editor.setTool(tool),
    }));
    return [
      { id: "open", group: "File", label: t("Open…"), keys: `${modKey}O`, run: () => session.chooseFile() },
      ...session.tabs
        .filter((tab) => tab.doc.id !== session.doc?.id)
        .map((tab) => ({
          id: `tab:${tab.doc.id}`,
          group: "Tabs",
          label: tab.doc.fileName ?? t("Untitled"),
          run: () => session.activate(tab.doc.id),
        })),
      { id: "next-tab", group: "Tabs", label: t("Next Tab"), keys: isMac ? "⇧⌘]" : "Ctrl+Tab", enabled: session.tabs.length > 1, run: () => session.cycle(1) },
      { id: "prev-tab", group: "Tabs", label: t("Previous Tab"), keys: isMac ? "⇧⌘[" : "Ctrl+Shift+Tab", enabled: session.tabs.length > 1, run: () => session.cycle(-1) },
      // Each language offered in its own words.
      ...LOCALES.filter((l) => l.id !== i18n.locale).map((l) => ({
        id: `language:${l.id}`,
        group: "View",
        // The language's own name first, so it can be found from any language.
        label: `${l.name} · ${t("Interface language")}`,
        run: () => i18n.use(l.id, true),
      })),
      ...(
        [
          ["normal", t("Normal Pages")],
          ["dark", t("Dark Pages")],
          ["sepia", t("Sepia Pages")],
        ] as [PageColors, string][]
      )
        .filter(([colors]) => colors !== reading.colors)
        .map(([colors, label]) => ({ id: `pages:${colors}`, group: "View", label, run: () => reading.set(colors) })),
      {
        id: "high-contrast",
        group: "View",
        label: contrast.on ? t("Turn High Contrast Off") : t("Turn High Contrast On"),
        run: () => contrast.toggle(),
      },
      {
        id: "side-by-side",
        group: "Tabs",
        label: session.beside === null ? t("Show Side by Side") : t("Hide Side by Side"),
        enabled: session.tabs.length > 1,
        run: () => session.showBeside(session.beside === null ? (session.tabs.find((tab) => tab.doc.id !== session.doc?.id)?.doc.id ?? null) : null),
      },
      ...session.recent
        .filter((r) => !session.tabs.some((tab) => tab.doc.path === r.path))
        .map((r) => ({
          id: `recent:${r.path}`,
          group: "Open Recent",
          label: r.path.split(/[\\/]/).pop() ?? r.path,
          run: () => session.openPath(r.path),
        })),
      { id: "save", group: "File", label: t("Save"), keys: `${modKey}S`, enabled: doc, run: () => session.save() },
      { id: "save-as", group: "File", label: t("Save As…"), keys: `${shift}${modKey}S`, enabled: doc, run: () => session.saveAs() },
      { id: "close", group: "File", label: t("Close Tab"), enabled: doc, run: () => session.close() },
      { id: "info", group: "File", label: t("Document Info"), enabled: doc, run: () => (infoOpen = true) },
      {
        id: "sanitize",
        group: "File",
        label: t("Remove Hidden Data…"),
        enabled: doc,
        run: () => (sanitizeOpen = true),
      },
      { id: "undo", group: "Edit", label: t("Undo"), keys: `${modKey}Z`, enabled: !!state?.canUndo, run: () => editor.undo() },
      { id: "redo", group: "Edit", label: t("Redo"), keys: `${shift}${modKey}Z`, enabled: !!state?.canRedo, run: () => editor.redo() },
      { id: "find", group: "Edit", label: t("Find"), keys: `${modKey}F`, enabled: doc, run: () => openSearch() },
      { id: "find-redact", group: "Edit", label: t("Find and Redact…"), enabled: doc, run: () => finder.show() },
      {
        id: "redact-image",
        group: "Edit",
        label: editor.redactAsImage ? t("Redact by Removing Content") : t("Redact as Image"),
        enabled: doc,
        run: () => {
          editor.redactAsImage = !editor.redactAsImage;
          editor.setTool("redact");
        },
      },
      ...tools,
      { id: "zoom-in", group: "View", label: t("Zoom In"), keys: `${modKey}+`, enabled: doc, run: () => viewer.zoomStep(1) },
      { id: "zoom-out", group: "View", label: t("Zoom Out"), keys: `${modKey}−`, enabled: doc, run: () => viewer.zoomStep(-1) },
      { id: "actual", group: "View", label: t("Actual Size"), keys: `${modKey}0`, enabled: doc, run: () => viewer.setZoom(1) },
      ...(
        [
          ["single", t("Single Page")],
          ["two", t("Two Pages")],
          ["two-cover", t("Two Pages, Cover Alone")],
        ] as [Spreads, string][]
      )
        .filter(([s]) => s !== viewer.spreads)
        .map(([s, label]) => ({ id: `spreads:${s}`, group: "View", label, enabled: doc, run: () => void viewer.setSpreads(s) })),
      {
        id: "read-aloud",
        group: "View",
        label: speech.active ? t("Stop Reading") : t("Read Aloud"),
        keys: isMac ? "⇧⌘U" : "Ctrl+Shift+U",
        enabled: doc && speech.available,
        run: toggleReading,
      },
      { id: "present", group: "View", label: t("Present"), keys: isMac ? "⇧⌘↩" : "F5", enabled: doc, run: () => void presentation.present() },
      {
        id: "fullscreen",
        group: "View",
        label: presentation.fullscreen ? t("Exit Full Screen") : t("Enter Full Screen"),
        keys: isMac ? "⌃⌘F" : "F11",
        run: () => void presentation.toggleFullscreen(),
      },
      { id: "fit-width", group: "View", label: t("Fit Width"), keys: `${modKey}9`, enabled: doc, run: () => viewer.setMode("fit-width") },
      { id: "fit-page", group: "View", label: t("Fit Page"), enabled: doc, run: () => viewer.setMode("fit-page") },
      { id: "sidebar", group: "View", label: sidebarOpen ? t("Hide Sidebar") : t("Show Sidebar"), enabled: doc, run: () => (sidebarOpen = !sidebarOpen) },
      { id: "first", group: "Go", label: t("First Page"), enabled: doc, run: () => viewer.goToPage(0) },
      { id: "last", group: "Go", label: t("Last Page"), enabled: doc, run: () => viewer.goToPage((viewer.doc?.pageCount ?? 1) - 1) },
      { id: "images-insert", group: "Pages", label: t("Insert Images…"), enabled: doc, run: () => void chooseImages("insert") },
      { id: "measure", group: "Tool", label: t("Measure…"), enabled: doc, run: () => measure.start() },
      { id: "crop", group: "Pages", label: t("Crop Pages…"), enabled: doc, run: () => void crop.start() },
      { id: "rot-left", group: "Pages", label: t("Rotate Left"), enabled: doc, run: () => pages.rotate(-90) },
      { id: "rot-right", group: "Pages", label: t("Rotate Right"), enabled: doc, run: () => pages.rotate(90) },
      { id: "blank", group: "Pages", label: t("Insert Blank Page"), enabled: doc, run: () => pages.insertBlank() },
      {
        id: "page-marks",
        group: "Pages",
        label: t("Headers, Footers & Watermark…"),
        enabled: doc,
        run: () => (marksOpen = true),
      },
      { id: "split", group: "Pages", label: t("Split into Files…"), enabled: doc, run: () => (splitOpen = true) },
      { id: "images-new", group: "File", label: t("New PDF from Images…"), run: () => void chooseImages("new") },
      { id: "protect", group: "File", label: t("Password Protection…"), enabled: doc, run: () => (protectOpen = true) },
      { id: "compress", group: "File", label: t("Compress…"), enabled: doc, run: () => (compressOpen = true) },
      { id: "print", group: "File", label: t("Print…"), keys: `${modKey}P`, enabled: doc, run: () => (printOpen = true) },
      { id: "digital-sign", group: "File", label: t("Sign with Digital ID…"), enabled: doc, run: () => (digitalSignOpen = true) },
      { id: "ocr", group: "File", label: t("Recognize Text (OCR)…"), enabled: doc, run: () => (ocrOpen = true) },
      { id: "compare", group: "File", label: t("Compare Documents…"), enabled: doc && !compare.running, run: () => void compare.start() },
      { id: "pdfa", group: "File", label: t("PDF/A Archive…"), enabled: doc, run: () => (pdfaOpen = true) },
      { id: "updates", group: "File", label: t("Check for Updates…"), enabled: updates.state === "idle", run: () => void updates.check() },
      { id: "flatten", group: "File", label: t("Flatten Annotations…"), enabled: doc, run: () => void flattenAll() },
      { id: "merge", group: "Pages", label: t("Insert Pages from PDF…"), enabled: doc, run: () => pages.merge() },
      { id: "extract", group: "Pages", label: t("Save Pages as PDF…"), enabled: doc, run: () => pages.extract() },
      { id: "delete-pages", group: "Pages", label: t("Delete Pages"), enabled: doc && (viewer.doc?.pageCount ?? 0) > 1, run: () => pages.remove() },
    ];
  }

  async function flattenAll() {
    const ok = await ask(
      t(
        "Annotations, stamps, signatures and form fields become part of the pages, as they print. They can no longer be moved, edited or filled in. Replies and hidden notes are removed. You can undo this until you close the document.",
      ),
      { title: t("Flatten Annotations?"), kind: "warning", okLabel: t("Flatten"), cancelLabel: t("Cancel") },
    );
    if (!ok) return;
    await editor.run(async (doc) => {
      const res = await editApi.flatten(doc, []);
      await editor.apply(res.state);
      editor.notice = res.value
        ? tn(res.value, "Flattened {n} page. Save to keep it.", "Flattened {n} pages. Save to keep it.")
        : t("There was nothing to flatten.");
    });
  }

  let chromeRevealed = $state(false);
  let chromeHeight = $state(0);

  function toggleReading() {
    if (speech.active) speech.stop();
    else void speech.readSelectionOrPage();
  }

  function onKeydown(event: KeyboardEvent) {
    const mod = isMac ? event.metaKey : event.ctrlKey;
    const key = event.key.toLowerCase();

    // Presenting takes every key it knows; the rest are ignored.
    if (presentation.active) {
      if (presentation.key(event) || !mod) event.preventDefault();
      if (!(mod && key === "q")) return;
    }
    if (session.doc && (isMac ? event.metaKey && event.shiftKey && event.key === "Enter" : event.key === "F5")) {
      event.preventDefault();
      void presentation.present();
      return;
    }
    if (session.doc && speech.available && mod && event.shiftKey && !event.altKey && key === "u") {
      event.preventDefault();
      toggleReading();
      return;
    }
    if (isMac ? event.metaKey && event.ctrlKey && key === "f" : event.key === "F11") {
      event.preventDefault();
      void presentation.toggleFullscreen();
      return;
    }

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
        else if (speech.active) speech.stop();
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

<svelte:window
  onkeydown={onKeydown}
  onmousemove={(e) => {
    if (presentation.fullscreen) chromeRevealed = e.clientY < (chromeRevealed ? chromeHeight + 8 : 6);
  }}
/>

<div class="app">
  <!-- In full screen the toolbar floats over the page, hidden until the
       pointer reaches the top edge or keyboard focus moves into it. -->
  <div
    class="chrome"
    class:floating={presentation.fullscreen}
    class:revealed={chromeRevealed}
    bind:clientHeight={chromeHeight}
  >
    <Toolbar bind:sidebarOpen onInfo={() => (infoOpen = true)} />
  </div>

  {#if viewer.doc}
    <ContextBar />
  {/if}

  {#if viewer.doc && viewer.search.open}
    <SearchBar bind:this={searchBar} />
  {/if}

  {#if viewer.doc && speech.active}
    <ReadAloudBar />
  {/if}

  {#if viewer.doc && crop.active}
    <CropBar />
  {/if}

  {#if viewer.doc && measure.active}
    <MeasureBar />
  {/if}

  {#if session.error}
    <div class="banner" role="alert">
      <span>{session.error}</span>
      <button onclick={() => (session.error = null)} aria-label={t("Dismiss")}>{t("Dismiss")}</button>
    </div>
  {/if}
  {#if updates.available}
    <div class="banner notice" role="status">
      <span>
        {#if updates.state === "downloading"}
          {updates.progress === null
            ? t("Downloading Feuillet {version}…", { version: updates.available.version })
            : t("Downloading Feuillet {version}… {percent} %", {
                version: updates.available.version,
                percent: Math.round(updates.progress * 100),
              })}
        {:else}
          {t("Feuillet {version} is available.", { version: updates.available.version })}
        {/if}
      </span>
      <span class="actions">
        <button class="primary" disabled={updates.state !== "idle"} onclick={() => void updates.install()}>{t("Install and Restart")}</button>
        <button disabled={updates.state !== "idle"} onclick={() => updates.later()}>{t("Later")}</button>
      </span>
    </div>
  {:else if updates.state === "installed"}
    <div class="banner notice" role="status">
      <span>{t("The update is installed. Restart Feuillet to use it.")}</span>
      <button class="primary" onclick={() => void updates.restart()}>{t("Restart")}</button>
    </div>
  {/if}
  {#if updates.message}
    <div class="banner notice" role="status">
      <span>{updates.message}</span>
      <button onclick={() => (updates.message = null)} aria-label={t("Dismiss")}>{t("Dismiss")}</button>
    </div>
  {/if}
  {#if editor.notice}
    <div class="banner notice" role="status">
      <span>{editor.notice}</span>
      <button onclick={() => (editor.notice = null)} aria-label={t("Dismiss")}>{t("Dismiss")}</button>
    </div>
  {/if}
  {#if editor.error}
    <div class="banner" role="alert">
      <span>{editor.error}</span>
      <button onclick={() => (editor.error = null)} aria-label={t("Dismiss")}>{t("Dismiss")}</button>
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
        <p>{t("Drop a PDF here, or")}</p>
        <button class="primary" onclick={() => session.chooseFile()} disabled={session.busy}>{t("Open a PDF…")}</button>
        <kbd>{modKey}O</kbd>
        <button class="link" onclick={() => chooseImages("new")} disabled={session.busy}>{t("New PDF from Images…")}</button>
        <RecentFiles />
      </div>
    {/if}
  </div>

  {#if dragging}
    <div class="drop" aria-hidden="true"><span>{t("Drop to open")}</span></div>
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
  {#if imagesDialog && (imagesDialog.mode === "new" || session.doc)}
    <ImagesDialog mode={imagesDialog.mode} files={imagesDialog.files} onClose={() => (imagesDialog = null)} />
  {/if}
  {#if protectOpen && session.doc}
    <ProtectDialog doc={session.doc.id} onClose={() => (protectOpen = false)} />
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

  {#if presentation.active && session.doc}
    <Presentation />
  {/if}
</div>

<!-- For screen readers: what just happened, and how to work page items with the keyboard. -->
<div class="sr-only" aria-live="polite" aria-atomic="true">{announcer.message}</div>
<p id="annot-keys" class="sr-only">{t("Enter edits its text. Arrow keys move it, Shift with them moves further. Delete removes it.")}</p>
<p id="object-keys" class="sr-only">{t("Enter edits text. Arrow keys move it, Shift with them moves further. Plus and minus resize an image. Delete removes it.")}</p>

<style>
  .app {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  .chrome.floating {
    position: fixed;
    inset: 0 0 auto;
    z-index: 50;
    transform: translateY(-100%);
    transition: transform 0.15s ease-out;
    box-shadow: 0 2px 8px rgb(0 0 0 / 20%);
  }
  .chrome.floating.revealed,
  .chrome.floating:focus-within {
    transform: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .chrome.floating {
      transition: none;
    }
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
  .empty .link {
    border: none;
    background: none;
    color: var(--accent);
    padding: 2px 4px;
  }
  .empty .link:hover {
    text-decoration: underline;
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
  .banner button.primary {
    color: #fff;
  }
  .banner .actions {
    display: flex;
    gap: 6px;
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
