// Scripted walk-throughs for manual QA without input automation. Run only when
// the debug backend reports FEUILLET_SMOKE (see smoke_mode):
//   FEUILLET_SMOKE=viewer        search, selection, tiles, page jumps
//   FEUILLET_SMOKE=edit:<path>   every annotation tool, undo/redo, Save As to <path>
//   FEUILLET_SMOKE=forms:<path>  fill a form, rotate, insert, reorder and delete
//                                pages, undo, Save As to <path>
//   FEUILLET_SMOKE=content:<path>  edit and add text, place pic.png from <path>'s
//                                folder, move it, white out, redact, command
//                                palette, find and redact, redact as image,
//                                Save As to <path>
//   FEUILLET_SMOKE=marks:<path>  Headers, Footers & Watermark from the palette
//                                on every page, then Save As to <path>
//   FEUILLET_SMOKE=tools:<folder>  Split into Files (every 10 pages) into
//                                <folder>, then Compress from the palette
//   FEUILLET_SMOKE=sign:<path>   draw in the signature dialog (not saved), place
//                                a stamp and a test signature, move it, Save As
//   FEUILLET_SMOKE=comments:<dir>  notes by two authors, a reply typed in the
//                                comments panel, filters, export to <dir>,
//                                deleting a thread; the author name is put back
//   FEUILLET_SMOKE=links:<path>  bookmarks added, renamed, nested and undone
//                                in the outline editor; a page link and a web
//                                link drawn with the Link tool; the page link
//                                followed with Select; Save As
//   FEUILLET_SMOKE=print:<path>  the Print dialog (opened with the shortcut,
//                                ranges checked, then cancelled); pages 2-3
//                                printed through the system into <path>
//                                without a panel ("sheet" instead of a path
//                                opens the real print sheet); flatten and undo
//   FEUILLET_SMOKE=tabs:<pdf>    opens <pdf> in a second tab; switching keeps
//                                each tab's page, edits and undo; side by side
//                                in step and swapped; closing a tab
//   FEUILLET_SMOKE=ocr:<word>    on a scanned file: Recognize Text from the
//                                palette (downloading the models if needed),
//                                Cancel mid-run, then all pages; <word> is
//                                searched for; a second run skips every page
//   FEUILLET_SMOKE=digisign:<folder>  creates a digital ID in <folder>, checks
//                                the dialog reads it, signs into <folder>,
//                                opens the signed copy, checks the signatures
//                                bar, then adds a note and saves: the
//                                signature must stay valid
//   FEUILLET_SMOKE=a11y           high contrast on and off from the palette;
//                                a note reached and moved with the keyboard,
//                                then deleted; a page object moved; arrows in
//                                a radio group; unnamed controls counted
//   FEUILLET_SMOKE=compare:<copy.pdf>  opens <copy.pdf> (a copy of the file),
//                                deletes its page 5 and adds a line on page 10
//                                without saving, compares from the palette,
//                                steps through the changes, edits the left
//                                one and compares again
//   FEUILLET_SMOKE=pdfa:<folder>  PDF/A Archive from the palette: lists the
//                                issues, converts, reopens the dialog (now
//                                clean), undoes, and saves a converted copy
//                                into <folder>
//   FEUILLET_SMOKE=fields        the Form tool: drags a text field and clicks
//                                a checkbox and a dropdown onto page 1, fills
//                                them, edits and deletes one, undoes
//   FEUILLET_SMOKE=sanitize:<path>  Remove Hidden Data from the palette, then
//                                Save As to <path>
//   FEUILLET_SMOKE=protect:<path>  Password Protection from the palette: an
//                                open password and no printing, Save As to
//                                <path>, reopened (the password prompt), then
//                                unlocked and removed
//   FEUILLET_SMOKE=crop          Crop Pages from the palette: the box resized
//                                by its handle, this page cropped, a range,
//                                white margins trimmed on every page, the
//                                whole page shown again, undo, Escape
//   FEUILLET_SMOKE=measure        Measure: a distance at actual size, an area,
//                                a scale set from a known length, then undo
//   FEUILLET_SMOKE=bates:<dir>   with a.pdf, b.pdf and c.pdf in <dir>: a
//                                Bates number on the open PDF, then the three
//                                files numbered into <dir>/out (made empty first)
//   FEUILLET_SMOKE=images:<dir>  with wide.png, wide.jpg and tall.heic in <dir>:
//                                New PDF from Images (A4, fit, reordered), then
//                                Insert Images after page 1 at their own size,
//                                undo
//   FEUILLET_SMOKE=speech        Read Aloud, silent: from the shortcut, word
//                                highlighting, pause and resume, a click on a
//                                word, a selection read to its end, speed,
//                                Escape
// Each step logs a line; screenshots are taken from outside on a timer.

import { tick } from "svelte";
import { securityApi, attachmentApi, contentApi, editApi, formApi, pageApi, recentApi, viewerApi } from "./api";
import { compare, describe } from "./compare.svelte";
import { announcer, contrast } from "./a11y.svelte";
import { i18n, t } from "./i18n.svelte";
import { finder } from "./finder.svelte";
import { content } from "./content.svelte";
import { forms, pages } from "./pages.svelte";
import { editor } from "./editor.svelte";
import { reading } from "./reading.svelte";
import { presentation } from "./presentation.svelte";
import { speech } from "./speech.svelte";
import { crop } from "./crop.svelte";
import { matches, threads, toCsv, toMarkdown } from "./comments";
import { session } from "./stores.svelte";
import { links } from "./links.svelte";
import { viewer } from "./viewer.svelte";

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
type Log = (level: string, value: unknown) => void;

export async function runSmoke(mode: string, log: Log) {
  // The steps find controls by their English names.
  await i18n.use("en");
  if (mode.startsWith("edit")) return runEdit(mode.slice("edit:".length), log);
  if (mode.startsWith("forms")) return runForms(mode.slice("forms:".length), log);
  if (mode.startsWith("content")) return runContent(mode.slice("content:".length), log);
  if (mode.startsWith("sanitize")) return runSanitize(mode.slice("sanitize:".length), log);
  if (mode.startsWith("marks")) return runMarks(mode.slice("marks:".length), log);
  if (mode.startsWith("tools")) return runTools(mode.slice("tools:".length), log);
  if (mode.startsWith("sign")) return runSign(mode.slice("sign:".length), log);
  if (mode.startsWith("comments")) return runComments(mode.slice("comments:".length), log);
  if (mode.startsWith("links")) return runLinks(mode.slice("links:".length), log);
  if (mode.startsWith("print")) return runPrint(mode.slice("print:".length), log);
  if (mode.startsWith("tabs")) return runTabs(mode.slice("tabs:".length), log);
  if (mode.startsWith("ocr")) return runOcr(mode.slice("ocr:".length), log);
  if (mode.startsWith("digisign")) return runDigitalSign(mode.slice("digisign:".length), log);
  if (mode.startsWith("fields")) return runFields(log);
  if (mode.startsWith("pdfa")) return runPdfa(mode.slice("pdfa:".length), log);
  if (mode.startsWith("compare")) return runCompare(mode.slice("compare:".length), log);
  if (mode.startsWith("a11y")) return runA11y(log);
  if (mode.startsWith("french")) return runLanguage(log, "fr");
  if (mode.startsWith("lang:")) return runLanguage(log, mode.slice("lang:".length));
  if (mode.startsWith("opened")) return runOpened(log);
  if (mode.startsWith("updates")) return runUpdates(log);
  if (mode === "colors") return runColors(log);
  if (mode === "present") return runPresent(log);
  if (mode === "spreads") return runSpreads(log);
  if (mode === "speech") return runSpeech(log);
  if (mode === "crop") return runCrop(log);
  if (mode === "measure") return runMeasure(log);
  if (mode.startsWith("bates:")) return runBates(log, mode.slice("bates:".length));
  if (mode.startsWith("images:")) return runImages(log, mode.slice("images:".length));
  if (mode.startsWith("protect:")) return runProtect(log, mode.slice("protect:".length));
  if (mode.startsWith("attachments:")) return runAttachments(log, mode.slice("attachments:".length));
  return runViewer(log);
}

async function runViewer(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  while (!viewer.doc) await wait(100);
  await openedFresh();
  await wait(2000);
  step(`opened ${viewer.doc.pageCount} pages at ${Math.round(viewer.zoom * 100)}%`);

  // 1. Search, then step to the 3rd hit.
  viewer.openSearch();
  viewer.search.query = "HexFiend";
  await viewer.runSearch();
  viewer.stepHit(1);
  viewer.stepHit(1);
  step(`search: ${viewer.search.results?.hits.length} hits, current ${viewer.search.index + 1} on page ${viewer.currentPage + 1}`);
  await wait(3000);

  // 2. Select the first lines of the current page's text layer and log the copy.
  viewer.closeSearch();
  viewer.goToPage(0);
  await wait(1500);
  const spans = document.querySelectorAll<HTMLElement>(".text-layer span:not(.sep)");
  if (spans.length > 4) {
    const range = document.createRange();
    range.setStartBefore(spans[0]!);
    range.setEndAfter(spans[3]!);
    const sel = getSelection()!;
    sel.removeAllRanges();
    sel.addRange(range);
    step(`selection: ${JSON.stringify(sel.toString())}`);
  } else {
    step(`text layer has ${spans.length} spans`);
  }
  await wait(3000);
  getSelection()?.removeAllRanges();

  // 3. Zoom to 600 % (tiles) on page 1's title.
  viewer.setZoom(6, { x: 120, y: 160 });
  await tick();
  await wait(4000);
  step(`zoom ${Math.round(viewer.zoom * 100)}%, tiled=${viewer.isTiled(viewer.currentPage)}, tiles in DOM=${document.querySelectorAll(".tile").length}`);
  await wait(1000);

  // 4. Back to fit page, jump far ahead.
  viewer.setMode("fit-page");
  await tick();
  viewer.goToPage(150);
  await wait(3000);
  const pageEl = document.querySelector(`[data-page="${viewer.currentPage + 1}"]`);
  const sharp = pageEl ? pageEl.querySelectorAll("img").length - pageEl.querySelectorAll("img.pending").length : 0;
  step(`fit page ${Math.round(viewer.zoom * 100)}%, current page ${viewer.currentPage + 1}, pages in DOM=${document.querySelectorAll("[data-page]").length}, loaded images on it=${sharp}, pending=${pageEl?.querySelectorAll("img.pending").length}`);
  step("done");
}

/** Fires a pointer gesture through `points` (page CSS px) on page `page`. */
async function gesture(page: number, points: [number, number][]) {
  const layer = document.querySelector<HTMLElement>(`[data-page="${page + 1}"] .annot-layer`);
  if (!layer) throw new Error(`no annotation layer on page ${page + 1}`);
  const origin = layer.getBoundingClientRect();
  const fire = (type: string, [x, y]: [number, number], target: Element = layer) =>
    target.dispatchEvent(
      new PointerEvent(type, {
        bubbles: true,
        cancelable: true,
        pointerId: 1,
        button: 0,
        buttons: type === "pointerup" ? 0 : 1,
        clientX: origin.left + x,
        clientY: origin.top + y,
      }),
    );
  await tick(); // let a newly picked tool's overlay mount first
  const first = points[0]!;
  const target = document.elementFromPoint(origin.left + first[0], origin.top + first[1]) ?? layer;
  fire("pointerdown", first, target);
  for (const p of points.slice(1)) {
    fire("pointermove", p, target);
    await wait(16);
  }
  fire("pointerup", points[points.length - 1]!, target);
  await tick();
}

async function typeInto(text: string) {
  await tick();
  const area = document.querySelector<HTMLTextAreaElement>(".prompt textarea");
  if (!area) throw new Error("no text field opened");
  area.value = text;
  area.dispatchEvent(new Event("input", { bubbles: true }));
  area.blur();
  await tick();
}

/** Waits for the document, then shows its first page at the default zoom:
 * a file opened before comes back at its saved view, which the steps below
 * do not expect. */
async function openedFresh() {
  while (!viewer.doc || !viewer.scroller) await wait(100);
  await wait(300);
  viewer.setMode("auto");
  await wait(200); // the zoom change scrolls once it has laid out
  viewer.goToPage(0);
}

async function runEdit(savePath: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const count = async () => (await editApi.listAnnots(viewer.doc!.id, 0)).annotations.map((a) => a.kind).join(",");
  try {
    while (!viewer.doc) await wait(100);
  await openedFresh();
    await wait(2000);
    step(`opened ${viewer.doc.pageCount} pages; dirty=${session.dirty}`);

    // 1. Highlight the first lines: select text with the highlight tool.
    editor.setTool("highlight");
    const spans = document.querySelectorAll<HTMLElement>('[data-page="1"] .text-layer span:not(.sep)');
    const range = document.createRange();
    range.setStart(spans[1]!.firstChild!, 0);
    range.setEnd(spans[2]!.firstChild!, spans[2]!.textContent!.length);
    getSelection()!.removeAllRanges();
    getSelection()!.addRange(range);
    viewer.scroller!.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
    await wait(1500);
    step(`highlight: ${await count()}; dirty=${session.dirty}`);

    // 2. Freehand, rectangle, ellipse and arrow.
    editor.setTool("ink");
    editor.drawColor = "#3e63dd";
    editor.width = 3;
    const wave: [number, number][] = [];
    for (let i = 0; i <= 40; i++) wave.push([100 + i * 6, 520 + Math.sin(i / 4) * 30]);
    await gesture(0, wave);
    editor.setTool("square");
    editor.drawColor = "#e5484d";
    await gesture(0, [[420, 470], [500, 520], [600, 580]]);
    editor.setTool("circle");
    await gesture(0, [[620, 470], [700, 580]]);
    editor.setTool("arrow");
    await gesture(0, [[120, 640], [300, 600], [420, 610]]);
    await wait(1500);
    step(`drawn: ${await count()}`);

    // 3. A text box and a note, typed in place.
    editor.setTool("text");
    editor.fontSize = 18;
    await gesture(0, [[120, 700]]);
    await typeInto("Typed in Feuillet\nsecond line");
    editor.setTool("note");
    await gesture(0, [[640, 120]]);
    await typeInto("A sticky note");
    await wait(1500);
    step(`text: ${await count()}`);

    // 4. Select the rectangle, drag it down, recolour it.
    editor.setTool("select");
    await wait(300);
    await gesture(0, [[425, 475], [450, 560], [460, 620]]);
    await editor.settle();
    await editor.load(0);
    const moved = editor.selectedAnnotation;
    step(`selected ${moved?.kind} at ${JSON.stringify(moved?.rect)}`);
    await editor.restyle({ color: "#30a46c" });
    await editor.settle();
    await wait(1500);
    step(`restyled: ${editor.selectedAnnotation?.color}`);
    await wait(2500); // screenshot: everything, rectangle selected

    // 5. Undo twice, redo once.
    editor.undo();
    editor.undo();
    await editor.settle();
    step(`after 2 undos: ${await count()}; canRedo=${editor.docState?.canRedo}`);
    editor.redo();
    await editor.settle();
    step(`after redo: ${await count()}; dirty=${session.dirty}`);

    // 6. The Comments tab.
    const tab = [...document.querySelectorAll<HTMLButtonElement>('.tabs [role="tab"]')].find((b) => b.textContent?.trim() === "Comments");
    tab?.click();
    await wait(1500);
    step(`sidebar lists ${document.querySelectorAll(".panel .thread").length} annotations`);

    // 7. Save As.
    if (savePath) {
      const info = await editApi.saveAs(viewer.doc.id, savePath);
      await session.refreshInfo();
      step(`saved as ${info.fileName}; dirty=${session.dirty}`);
    }
    await wait(2500); // screenshot: sidebar and title
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

/** Drags across the thumbnails with pointer events, from one page to before another. */
async function dragThumb(from: number, before: number) {
  const list = document.querySelector<HTMLElement>(".thumbs")!;
  const src = list.querySelector<HTMLElement>(`[data-index="${from}"]`)!;
  const dst = list.querySelector<HTMLElement>(`[data-index="${before}"]`)!;
  const a = src.getBoundingClientRect();
  const b = dst.getBoundingClientRect();
  const opts = (x: number, y: number) => ({ bubbles: true, pointerId: 7, button: 0, clientX: x, clientY: y });
  src.dispatchEvent(new PointerEvent("pointerdown", opts(a.x + 20, a.y + 20)));
  for (let i = 1; i <= 6; i++) {
    const y = a.y + 20 + ((b.y + 4 - (a.y + 20)) * i) / 6;
    list.dispatchEvent(new PointerEvent("pointermove", opts(b.x + 20, y)));
    await wait(30);
  }
  list.dispatchEvent(new PointerEvent("pointerup", opts(b.x + 20, b.y + 4)));
  await editor.settle();
}

async function runForms(savePath: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const values = async () =>
    (await formApi.fields(viewer.doc!.id)).fields.map((f) => `${f.name}=${f.value ?? "-"}`).join(" ");
  const widths = () => viewer.doc!.pages.map((p) => Math.round(p.width)).join(",");
  try {
    while (!viewer.doc) await wait(100);
  await openedFresh();
    await wait(2000);
    step(`opened ${viewer.doc.pageCount} pages; ${forms.fields.length} fields: ${await values()}`);

    // 1. Fill the form through the overlay controls.
    const input = document.querySelector<HTMLInputElement>('.form-layer input[aria-label="name"]')!;
    input.focus();
    input.value = "Grace Hopper";
    input.blur();
    document.querySelector<HTMLButtonElement>('.form-layer [role="checkbox"]')!.click();
    await editor.settle();
    document.querySelector<HTMLButtonElement>('.form-layer [role="radio"][aria-label="size: L"]')!.click();
    await editor.settle();
    const select = document.querySelector<HTMLSelectElement>(".form-layer select")!;
    select.value = "Blue";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    await editor.settle();
    await wait(1500);
    step(`filled: ${await values()}; dirty=${session.dirty}`);
    await wait(2500); // screenshot: filled form

    // 2. Page operations from the thumbnails.
    const thumbs = () => document.querySelectorAll<HTMLButtonElement>(".thumb");
    thumbs()[1]!.click();
    document.querySelector<HTMLButtonElement>('[aria-label="Rotate right"]')!.click();
    await editor.settle();
    step(`rotated page 2: ${widths()}`);
    document.querySelector<HTMLButtonElement>('[aria-label="Insert blank page"]')!.click();
    await editor.settle();
    await tick();
    step(`inserted blank: ${viewer.doc.pageCount} pages; ${widths()}; picked ${[...pages.selected]}`);
    await dragThumb(2, 0);
    await tick();
    step(`dragged page 3 to the front: ${widths()}; picked ${[...pages.selected]}`);
    await wait(2500); // screenshot: thumbnails after reorder
    thumbs()[0]!.click();
    thumbs()[0]!.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true }));
    await editor.settle();
    await tick();
    step(`deleted page 1: ${viewer.doc.pageCount} pages; ${widths()}`);

    // 3. Undo the page operations; the form keeps its values.
    for (let i = 0; i < 4; i++) editor.undo();
    await editor.settle();
    await tick();
    step(`after 4 undos: ${viewer.doc.pageCount} pages; ${widths()}; ${await values()}`);

    if (savePath) {
      const info = await editApi.saveAs(viewer.doc.id, savePath);
      await session.refreshInfo();
      step(`saved as ${info.fileName}; dirty=${session.dirty}`);
    }
    await wait(2500); // screenshot: final
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runContent(savePath: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const objects = async () => (await contentApi.objects(viewer.doc!.id, 0)).objects;
  const texts = async () => (await objects()).filter((o) => o.kind === "text").map((o) => o.text);
  try {
    while (!viewer.doc) await wait(100);
  await openedFresh();
    await wait(2000);
    step(`opened; page 1 has ${(await objects()).length} objects`);

    // 1. Edit a text run in place.
    editor.setTool("edit");
    await wait(800);
    const run = document.querySelector<HTMLElement>('[data-page="1"] .content-layer .obj.text')!;
    const before = run.title;
    run.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, pointerId: 1 }));
    await tick();
    await wait(100);
    const input = document.querySelector<HTMLInputElement>(".run-edit")!;
    step(`editing "${input.value}" (${before})`);
    input.value = "Edited by Feuillet";
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await editor.settle();
    step(`after edit: ${(await texts()).slice(0, 3).join(" | ")}`);

    // 2. Add text on empty space.
    await wait(500);
    await gesture(0, [[40, 30]]);
    await typeInto("Added to the page itself");
    await editor.settle();
    step(`added: ${(await texts()).filter((t) => t?.includes("Added")).join(",")}`);

    // 3. Place an image, then move and resize it.
    const dir = savePath.slice(0, savePath.lastIndexOf("/"));
    const rect = { left: 300, bottom: 300, right: 500, top: 450 };
    await editor.run(async (doc) => editor.apply((await contentApi.addImage(doc, 0, `${dir}/pic.png`, rect)).state));
    await wait(800);
    const img = document.querySelector<HTMLElement>('[data-page="1"] .content-layer .obj.image')!;
    const box = img.getBoundingClientRect();
    const layerBox = img.parentElement!.getBoundingClientRect();
    const [x, y] = [box.left - layerBox.left + 20, box.top - layerBox.top + 20];
    await gesture(0, [[x, y], [x + 60, y + 40], [x + 120, y + 80]]);
    await editor.settle();
    const image = (await objects()).find((o) => o.kind === "image");
    step(`image at ${JSON.stringify(image?.rect)} ${image?.pixels}`);
    await wait(2500); // screenshot: edited text, added text, image

    // 4. White out and redact.
    editor.setTool("whiteout");
    await gesture(0, [[60, 300], [400, 340]]);
    editor.setTool("redact");
    await gesture(0, [[60, 200], [500, 260]]);
    await editor.settle();
    step(`notice: ${editor.notice}; error: ${editor.error}`);
    await wait(2500); // screenshot: redaction

    // 5. Command palette: rotate the page, then undo it.
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true, ctrlKey: true, bubbles: true }));
    await tick();
    const field = document.querySelector<HTMLInputElement>(".palette input")!;
    field.value = "rotate right";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    await tick();
    const first = document.querySelector(".palette li.active")?.textContent?.trim();
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await wait(300);
    await editor.settle();
    step(`palette ran "${first}": page 1 is ${Math.round(viewer.doc.pages[0]!.width)} wide`);
    editor.undo();
    await editor.settle();
    content.selected = null;

    // 6. Find and Redact: every "Apple", but keep the first one.
    finder.show();
    await tick();
    finder.query = "Apple";
    finder.wholeWord = true;
    finder.kinds.emails = true;
    await finder.run();
    const found = finder.results?.findings ?? [];
    const kinds = [...new Set(found.map((f) => f.kind))].join(",");
    step(`found ${found.length} (${kinds}) on ${new Set(found.map((f) => f.page)).size} pages; panel ${!!document.querySelector(".finder")}; marks ${document.querySelectorAll(".proposed").length}`);
    finder.toggle(0);
    const kept = found[0];
    await wait(2500); // screenshot: the panel and the marks
    const objectsBefore = (await contentApi.objects(viewer.doc.id, kept?.page ?? 0)).objects.length;
    await finder.apply();
    await editor.settle();
    const left = await viewerApi.search(viewer.doc.id, "Apple", { matchCase: false, wholeWord: true });
    step(`redacted ${finder.open ? "(panel still open)" : ""}: ${editor.notice}; "Apple" left: ${left.hits.length} (kept page ${(kept?.page ?? -1) + 1}); objects on that page ${objectsBefore}→${(await contentApi.objects(viewer.doc.id, kept?.page ?? 0)).objects.length}`);

    // 7. Redact as image on page 2.
    editor.redactAsImage = true;
    editor.setTool("redact");
    viewer.goToPage(1);
    await wait(500);
    await gesture(1, [[60, 120], [400, 180]]);
    await editor.settle();
    const page2 = await viewerApi.pageText(viewer.doc.id, 1);
    step(`as image: ${editor.notice?.slice(0, 80)}…; page 2 text runs: ${page2.runs.length}; error: ${editor.error}`);
    editor.redactAsImage = false;
    await wait(1000);

    // 8. Edit a paragraph on page 4 as one block.
    editor.setTool("edit");
    viewer.goToPage(3);
    await wait(800);
    const objs4 = (await contentApi.objects(viewer.doc.id, 3)).objects.filter((o) => o.kind === "text");
    let para = null;
    for (const o of objs4) {
      const p = await contentApi.paragraphAt(viewer.doc.id, 3, o.index);
      if (p.lines >= 3) {
        para = { o, p };
        break;
      }
    }
    if (!para) throw new Error("no paragraph of 3+ lines on page 4");
    await content.beginEdit(3, para.o.index);
    await wait(500);
    const area = document.querySelector<HTMLTextAreaElement>(".paragraph-edit");
    step(`paragraph: ${para.p.lines} lines, ${para.p.text.length} chars; text area ${!!area}`);
    if (area) {
      area.value = "EDITED " + area.value + " The end.";
      area.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", metaKey: true, ctrlKey: true, bubbles: true }));
    }
    await wait(300);
    await editor.settle();
    const after = await contentApi.paragraphAt(viewer.doc.id, 3, para.o.index).catch(() => null);
    const page4 = (await viewerApi.pageText(viewer.doc.id, 3)).runs.map((r) => r.text).join(" ");
    step(`paragraph edited: ${page4.includes("EDITED") && page4.includes("The end.")}; lines now ${after?.lines}; notice: ${editor.notice}; error: ${editor.error}`);
    await wait(1000);

    if (savePath) {
      const info = await editApi.saveAs(viewer.doc.id, savePath);
      await session.refreshInfo();
      step(`saved as ${info.fileName}; dirty=${session.dirty}`);
    }
    await wait(2000);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runSanitize(savePath: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(1000);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true, ctrlKey: true, bubbles: true }));
    await tick();
    const pal = document.querySelector<HTMLInputElement>(".palette input")!;
    pal.value = "hidden data";
    pal.dispatchEvent(new Event("input", { bubbles: true }));
    await tick();
    pal.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await wait(1500);
    const rows = [...document.querySelectorAll('[aria-label="Remove hidden data"] li')].map((li) =>
      li.querySelector(".name")?.textContent + "=" + li.querySelector(".count")?.textContent,
    );
    const producer = session.doc?.metadata.producer;
    step(`hidden data: ${rows.join(", ")}; producer before: ${producer}`);
    document.querySelector<HTMLButtonElement>('[aria-label="Remove hidden data"] button.primary')?.click();
    await wait(800);
    await editor.settle();
    step(`sanitized: ${editor.notice}; dialog open ${!!document.querySelector('[aria-label="Remove hidden data"]')}; producer now: ${session.doc?.metadata.producer}; error: ${editor.error}`);

    editor.undo();
    await editor.settle();
    step(`undone: producer ${session.doc?.metadata.producer}`);
    editor.redo();
    await editor.settle();
    if (savePath && viewer.doc) {
      const info = await editApi.saveAs(viewer.doc.id, savePath);
      step(`saved as ${info.fileName}`);
    }
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runMarks(savePath: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(1000);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true, ctrlKey: true, bubbles: true }));
    await tick();
    const pal = document.querySelector<HTMLInputElement>(".palette input")!;
    pal.value = "headers footers";
    pal.dispatchEvent(new Event("input", { bubbles: true }));
    await tick();
    pal.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await wait(800);
    const dialog = document.querySelector('[aria-label="Headers, footers and watermark"]');
    const button = (label: string) =>
      [...(dialog?.querySelectorAll("button") ?? [])].find((b) => b.textContent?.trim() === label);
    button("Page X of Y")?.click();
    const toggle = dialog?.querySelector<HTMLInputElement>("legend input[type=checkbox]");
    toggle?.click();
    await tick();
    const started = performance.now();
    button("Apply")?.click();
    await wait(300);
    await editor.settle();
    const took = ((performance.now() - started) / 1000).toFixed(1);
    const first = (await viewerApi.pageText(viewer.doc.id, 0)).runs.map((r) => r.text).join(" ");
    const last = (await viewerApi.pageText(viewer.doc.id, viewer.doc.pageCount - 1)).runs.map((r) => r.text).join(" ");
    step(`applied in ${took}s: dialog ${!!dialog}; page 1 has "Page 1 of": ${first.includes("Page 1 of")}, DRAFT: ${first.includes("DRAFT")}; last page has "Page ${viewer.doc.pageCount} of": ${last.includes(`Page ${viewer.doc.pageCount} of`)}; notice: ${editor.notice}; error: ${editor.error}`);
    await wait(1000);
    if (savePath) {
      const info = await editApi.saveAs(viewer.doc.id, savePath);
      step(`saved as ${info.fileName}`);
    }
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function palette(query: string) {
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true, ctrlKey: true, bubbles: true }));
  await tick();
  const pal = document.querySelector<HTMLInputElement>(".palette input")!;
  pal.value = query;
  pal.dispatchEvent(new Event("input", { bubbles: true }));
  await tick();
  pal.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  await wait(600);
}

async function runTools(folder: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(1000);
    // Split: the dialog's preview, then the same split it would run (the
    // folder picker is a native window a script cannot answer).
    await palette("split into files");
    const dialog = document.querySelector('[aria-label="Split"]');
    const every = dialog?.querySelector<HTMLInputElement>('input[type="number"]');
    if (every) {
      every.value = "10";
      every.dispatchEvent(new Event("input", { bubbles: true }));
    }
    await tick();
    step(`split dialog: ${dialog?.querySelector(".preview")?.textContent}`);
    dialog?.querySelectorAll<HTMLButtonElement>(".actions button")[0]?.click();
    const n = viewer.doc.pageCount;
    const parts: [number[], string][] = [];
    for (let p = 0; p < n; p += 10) {
      const pages = Array.from({ length: Math.min(10, n - p) }, (_, i) => p + i);
      parts.push([pages, `${folder}/part ${parts.length + 1}.pdf`]);
    }
    step(`split wrote ${await contentApi.split(viewer.doc.id, parts)} files`);

    // Compress, Standard.
    await palette("compress");
    const started = performance.now();
    document.querySelector<HTMLButtonElement>('[aria-label="Compress"] button.primary')?.click();
    await wait(300);
    await editor.settle();
    step(`compressed in ${((performance.now() - started) / 1000).toFixed(1)}s: ${editor.notice}; error: ${editor.error}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runSign(savePath: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(1000);
    const doc = viewer.doc.id;

    // The dialog: draw a stroke, check Save turns on, then cancel so the
    // user's saved signature is left alone.
    editor.signatureDialog = true;
    await wait(400);
    const pad = document.querySelector<HTMLCanvasElement>('[aria-label="Signature"] canvas');
    if (pad) {
      const r = pad.getBoundingClientRect();
      const fire = (type: string, x: number, y: number) =>
        pad.dispatchEvent(new PointerEvent(type, { clientX: r.left + x, clientY: r.top + y, pointerId: 1, bubbles: true }));
      fire("pointerdown", 40, 100);
      for (let i = 1; i <= 20; i++) fire("pointermove", 40 + i * 20, 100 - Math.sin(i / 2) * 40);
      fire("pointerup", 440, 100);
    }
    await tick();
    const save = document.querySelector<HTMLButtonElement>('[aria-label="Signature"] button.primary');
    step(`signature dialog: canvas ${!!pad}, Save enabled after drawing: ${save ? !save.disabled : "no button"}`);
    editor.signatureDialog = false;
    await tick();

    // A test signature, given to the editor directly.
    const c = document.createElement("canvas");
    c.width = 300;
    c.height = 100;
    const g = c.getContext("2d")!;
    g.lineWidth = 4;
    g.beginPath();
    g.moveTo(10, 80);
    g.bezierCurveTo(80, 0, 150, 100, 290, 20);
    g.stroke();
    const blob = await new Promise<Blob | null>((res) => c.toBlob(res, "image/png"));
    editor.setSignature(Array.from(new Uint8Array(await blob!.arrayBuffer())));

    // A stamp by clicking, then the signature by dragging a box.
    editor.stampLabel = "Approved";
    editor.setTool("stamp");
    await wait(200);
    await gesture(0, [[80, 80], [80, 80]]);
    await editor.settle();
    editor.setTool("sign");
    editor.signatureDialog = false;
    await wait(200);
    await gesture(0, [[300, 500], [480, 560]]);
    await editor.settle();
    let list = (await editApi.listAnnots(doc, 0)).annotations;
    const kinds = list.map((a) => a.kind).filter((k) => k === "stamp" || k === "signature");
    step(`placed: ${kinds.join(", ")}; error: ${editor.error}`);
    const sig = list.find((a) => a.kind === "signature");
    if (sig) {
      await editor.update(0, sig.index, { op: "move", dx: 0, dy: -40 });
      await editor.settle();
      list = (await editApi.listAnnots(doc, 0)).annotations;
      const moved = list.find((a) => a.kind === "signature");
      step(`signature moved by ${Math.round((moved?.rect.top ?? 0) - sig.rect.top)} pt`);
    }
    editor.setTool("select");
    await wait(1500);
    if (savePath) {
      const info = await editApi.saveAs(doc, savePath);
      step(`saved as ${info.fileName}`);
    }
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runComments(dir: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const before = localStorage.getItem("feuillet.author");
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(1000);
    const doc = viewer.doc.id;
    step(`author at start: ${editor.author ? "set" : "empty"}`);

    const note = (y: number, text: string) => ({ kind: "note" as const, at: { x: 120, y }, text, color: "#ffd400" as const });
    await editor.setAuthor("Smoke Ada");
    await editor.add(0, note(700, "Check this figure"), false);
    await editor.setAuthor("Smoke Grace");
    await editor.add(0, note(600, "Typo here"), false);
    await editor.add(1, { kind: "markup", style: "highlight", quads: [{ left: 72, bottom: 700, right: 300, top: 712 }], color: "#ffd400" }, false);
    await editor.settle();

    // Reply through the panel.
    const tab = [...document.querySelectorAll<HTMLButtonElement>('[role="tab"]')].find((b) => b.textContent?.trim() === "Comments");
    tab?.click();
    await wait(800);
    const replyLinks = () => [...document.querySelectorAll<HTMLButtonElement>(".panel button.add-reply")];
    step(`panel threads: ${document.querySelectorAll(".panel .thread").length}, reply links: ${replyLinks().length}`);
    replyLinks()[0]?.click();
    await tick();
    const area = document.querySelector<HTMLTextAreaElement>(".panel .compose textarea");
    if (area) {
      area.value = "Fixed in v2";
      area.dispatchEvent(new Event("input", { bubbles: true }));
    }
    await tick();
    document.querySelector<HTMLButtonElement>(".panel .compose button.primary")?.click();
    await editor.settle();
    await wait(800);
    const replies = document.querySelectorAll(".panel .reply");
    step(`replies shown: ${replies.length}, text: ${replies[0]?.querySelector(".body")?.textContent}, by: ${replies[0]?.querySelector(".by")?.textContent}`);

    // Filters, as the panel applies them.
    const all = threads(await editApi.allAnnots(doc));
    const byAda = all.filter((t) => matches(t, { kind: "", author: "Smoke Ada" })).length;
    const notes = all.filter((t) => matches(t, { kind: "Note", author: "" })).length;
    step(`threads ${all.length}; by Ada ${byAda}; notes ${notes}`);
    const select = document.querySelector<HTMLSelectElement>('.panel select[aria-label="Author"]');
    step(`author options: ${[...(select?.options ?? [])].map((o) => o.text).join(" | ")}`);
    if (select) {
      select.value = "Smoke Ada";
      select.dispatchEvent(new Event("change", { bubbles: true }));
    }
    await tick();
    step(`threads shown filtered by Ada: ${document.querySelectorAll(".panel .thread").length}`);

    if (dir) {
      await editApi.writeTextFile(`${dir}/comments.md`, toMarkdown("smoke", all));
      await editApi.writeTextFile(`${dir}/comments.csv`, toCsv(all));
      step("exported");
    }

    // Deleting a note takes its reply with it.
    const first = all.find((t) => t.replies.length);
    if (first) {
      await editor.remove(first.page, first.root.index);
      await editor.settle();
      const left = (await editApi.listAnnots(doc, first.page)).annotations.length;
      step(`after deleting the thread, page ${first.page + 1} has ${left}`);
    }
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  } finally {
    if (before === null) localStorage.removeItem("feuillet.author");
    else localStorage.setItem("feuillet.author", before);
  }
}

async function runLinks(savePath: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const click = (sel: string, text?: string) => {
    const el = [...document.querySelectorAll<HTMLElement>(sel)].find((e) => text === undefined || e.textContent?.trim() === text);
    if (!el) throw new Error(`nothing to click: ${sel} ${text ?? ""}`);
    el.click();
  };
  const type = (sel: string, value: string) => {
    const el = document.querySelector<HTMLInputElement>(sel);
    if (!el) throw new Error(`no input ${sel}`);
    el.value = value;
    el.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const outline = () =>
    session.outline.map((o) => `${o.title}:${o.page === null ? "-" : o.page + 1}${o.children.length ? `[${o.children.map((c) => `${c.title}:${(c.page ?? -1) + 1}`).join(",")}]` : ""}`).join(", ");
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(1000);
    const doc = viewer.doc.id;
    const start = session.outline.length;
    step(`outline at start: ${start} top-level`);

    // Bookmarks, through the editor.
    click('[role="tab"]', "Outline");
    await tick();
    click(".sidebar button", start ? "Edit Bookmarks" : "Add Bookmarks…");
    await tick();
    click(".outline-editor .bar button", "Add Bookmark");
    await editor.settle();
    await wait(300);
    type(".outline-editor input.rename", "Smoke chapter");
    document.querySelector<HTMLInputElement>(".outline-editor input.rename")?.dispatchEvent(new FocusEvent("blur"));
    await editor.settle();
    await wait(300);
    viewer.goToPage(4);
    await wait(500);
    click(".outline-editor .bar button", "Add Bookmark");
    await editor.settle();
    await wait(300);
    document.querySelector<HTMLInputElement>(".outline-editor input.rename")?.dispatchEvent(new FocusEvent("blur"));
    await wait(100);
    click('.outline-editor .actions button[aria-label="Indent"]');
    await editor.settle();
    await wait(300);
    step(`outline after edits: ${session.outline.length} top-level; last: ${outline().split(", ").slice(-1)[0]}`);
    editor.undo();
    await editor.settle();
    await wait(300);
    step(`after undo, last: ${outline().split(", ").slice(-2).join(", ")}`);
    editor.redo();
    await editor.settle();
    await wait(300);
    click(".outline-editor .bar button", "Done");

    // Links, drawn with the Link tool.
    viewer.goToPage(0);
    await wait(500);
    editor.setTool("link");
    await wait(300);
    await gesture(0, [[100, 100], [180, 120], [260, 140]]);
    await wait(200);
    type('.link-editor input[aria-label="Page number"]', "4");
    await tick();
    click(".link-editor button.primary");
    await editor.settle();
    await gesture(0, [[100, 200], [260, 240]]);
    await wait(200);
    click('.link-editor button[role="radio"]', "Web or e-mail");
    await tick();
    type('.link-editor input[aria-label="Web address"]', "https://example.com/feuillet");
    await tick();
    click(".link-editor button.primary");
    await editor.settle();
    const listed = (await editApi.links(doc, 0)).links;
    step(`links on page 1: ${listed.map((l) => (l.target.kind === "page" ? `page ${l.target.page + 1}` : l.target.kind === "uri" ? l.target.uri : "other")).join(", ")}`);

    // Follow the page link with Select (not the web one: it would open a browser).
    editor.setTool("select");
    await wait(500);
    const pageLink = listed.find((l) => l.target.kind === "page");
    const buttons = [...document.querySelectorAll<HTMLButtonElement>('[data-page="1"] .link-layer .link')];
    step(`link buttons: ${buttons.length}; titles: ${buttons.map((b) => b.title).join(" | ")}`);
    buttons.find((b) => b.title.startsWith("Go to page"))?.click();
    await wait(800);
    step(`followed to page ${viewer.currentPage + 1} (wanted ${pageLink && pageLink.target.kind === "page" ? pageLink.target.page + 1 : "?"})`);
    step(`link editor closed: ${links.editing === null}`);

    if (savePath) {
      await wait(500);
      const info = await editApi.saveAs(doc, savePath);
      step(`saved as ${info.fileName}`);
    }
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runPrint(outPath: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(1000);
    const doc = viewer.doc.id;
    await editor.add(1, { kind: "shape", shape: "square", rect: { left: 100, bottom: 300, right: 300, top: 500 }, color: "#e5484d", width: 6 }, false);
    await editor.settle();

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "p", metaKey: true, ctrlKey: !/Mac/.test(navigator.platform), bubbles: true }));
    await wait(300);
    const dialog = document.querySelector('[role="dialog"][aria-label="Print"]');
    step(`dialog: ${!!dialog}; ${dialog?.querySelector("label")?.textContent?.trim()}`);
    const range = dialog?.querySelector<HTMLInputElement>('input[aria-label="Page ranges"]');
    const printButton = () => dialog?.querySelector<HTMLButtonElement>("button.primary");
    if (range) {
      range.dispatchEvent(new FocusEvent("focus"));
      range.value = "999";
      range.dispatchEvent(new Event("input", { bubbles: true }));
      await tick();
      step(`"999": error "${dialog?.querySelector(".error")?.textContent}", Print enabled ${!printButton()?.disabled}`);
      range.value = "2-3";
      range.dispatchEvent(new Event("input", { bubbles: true }));
      await tick();
      step(`"2-3": Print enabled ${!printButton()?.disabled}`);
    }
    [...(dialog?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent === "Cancel")?.click();
    await tick();

    if (outPath === "sheet") {
      // The real print sheet on this window; the run then ends and the app is stopped.
      const how = await editApi.print(doc, [1, 2], true, "Smoke print");
      step(`print sheet requested (${how})`);
        step("app still running with the sheet open");
    } else if (outPath) {
      const t = performance.now();
      const how = await editApi.print(doc, [1, 2], true, "Smoke print", outPath);
      step(`printed through the system (${how}) in ${((performance.now() - t) / 1000).toFixed(1)}s`);
    }

    const flat = await editApi.flatten(doc, []);
    await editor.apply(flat.state);
    const left = (await editApi.listAnnots(doc, 1)).annotations.length;
    step(`flattened ${flat.value} page(s); annotations left on page 2: ${left}`);
    editor.undo();
    await editor.settle();
    step(`after undo: ${(await editApi.listAnnots(doc, 1)).annotations.length} on page 2`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runTabs(second: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const name = () => session.doc?.fileName;
  const settled = async () => {
    await editor.settle();
    await wait(700);
  };
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(800);
    const first = session.doc!.id;
    viewer.goToPage(2);
    await wait(500);

    await session.openPath(second);
    await settled();
    step(`tabs: ${session.tabs.map((t) => t.doc.fileName).join(", ")}; active ${name()}; tab bar ${!!document.querySelector(".tabbar")}`);
    await editor.add(0, { kind: "note", at: { x: 100, y: 100 }, text: "tab note", color: "#ffd400" }, false);
    await editor.settle();
    step(`second dirty: ${session.dirty}`);

    await session.cycle(1);
    await settled();
    step(`after switching: active ${name()}, viewer ${viewer.doc?.fileName}, page ${viewer.currentPage + 1}, dirty ${session.dirty}, can undo ${editor.docState?.canUndo}`);
    const dots = [...document.querySelectorAll(".tabbar .tab")].map((t) => `${t.querySelector(".name")?.textContent?.trim()}`);
    step(`tab labels: ${dots.join(" | ")}`);

    await session.openPath(viewer.doc!.path!);
    await settled();
    step(`opening it again: ${session.tabs.length} tabs, active ${name()}`);

    // Side by side, in step.
    const other = session.tabs.find((t) => t.doc.id !== first)!.doc.id;
    session.showBeside(other);
    await wait(1500);
    const imgs = [...document.querySelectorAll<HTMLImageElement>(".pane img")];
    step(`beside: ${session.tabs.find((t) => t.doc.id === session.beside)?.doc.fileName}; images ${imgs.length}, loaded ${imgs.filter((i) => i.complete && i.naturalWidth > 0).length}`);
    viewer.goToPage(1);
    await wait(800);
    step(`in step: left page ${viewer.currentPage + 1}, pane says "${document.querySelector(".pane footer")?.textContent}"`);
    await session.swapBeside();
    await settled();
    step(`swapped: active ${name()} (dirty ${session.dirty}), beside ${session.tabs.find((t) => t.doc.id === session.beside)?.doc.fileName}`);
    const notes = (await editApi.listAnnots(session.doc!.id, 0)).annotations.filter((a) => a.contents === "tab note").length;
    step(`the note is still there: ${notes}`);

    // Undo the note, then close that tab: no question to answer.
    editor.undo();
    await editor.settle();
    const closing = name();
    await session.closeTab(session.doc!.id);
    await settled();
    step(`closed ${closing}: ${session.tabs.length} tab(s), active ${name()}, beside ${session.beside}, tab bar ${!!document.querySelector(".tabbar")}`);
    step(`page after return: ${viewer.currentPage + 1}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runOcr(spec: string, log: Log) {
  // "word" or "word:lang": the second reads with the system's engine.
  const [word = "", language] = spec.split(":");
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const dialog = () => document.querySelector('[role="dialog"][aria-label="Recognize Text"]');
  const primary = () => dialog()?.querySelector<HTMLButtonElement>("button.primary");
  const until = async (ok: () => boolean, ms: number) => {
    const end = performance.now() + ms;
    while (!ok() && performance.now() < end) await wait(100);
    return ok();
  };
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(800);
    const doc = viewer.doc.id;
    const before = await viewerApi.search(doc, word, { matchCase: false, wholeWord: false });
    step(`before: "${word}" found ${before.hits.length} times`);

    await palette("Recognize Text");
    await until(() => !!primary(), 3000);
    const select = () => dialog()?.querySelector<HTMLSelectElement>("label.language select");
    step(`system languages: ${select() ? [...select()!.options].map((o) => o.value).filter(Boolean).join(", ") : "none"}; starts on "${select()?.value ?? ""}"`);
    if (language) {
      const s = select();
      if (!s || ![...s.options].some((o) => o.value === language)) throw new Error(`no system language ${language}`);
      s.value = language;
      s.dispatchEvent(new Event("change", { bubbles: true }));
      await wait(200);
      step(`language: ${s.value}; button: ${primary()?.textContent}`);
    }
    if (primary()?.textContent?.startsWith("Download")) {
      step(`models missing; ${primary()!.textContent}`);
      const t = performance.now();
      primary()!.click();
      const ok = await until(() => primary()?.textContent === "Recognize Text", 120000);
      step(`downloaded: ${ok} in ${((performance.now() - t) / 1000).toFixed(1)}s`);
    } else step("models already installed");

    // Cancel during a run: nothing is written.
    const undoBefore = editor.docState?.canUndo;
    primary()!.click();
    await until(() => !!dialog()?.querySelector('[role="status"]')?.textContent?.includes("Reading page"), 10000);
    [...(dialog()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent === "Cancel")?.click();
    await until(() => !primary()?.disabled, 20000);
    step(`cancelled: dialog open ${!!dialog()}, can undo ${editor.docState?.canUndo} (was ${undoBefore})`);

    // The real run.
    const t = performance.now();
    primary()!.click();
    await until(() => !dialog(), 120000);
    step(`run: ${((performance.now() - t) / 1000).toFixed(1)}s; notice: ${editor.notice}; error: ${editor.error ?? dialog()?.querySelector(".error")?.textContent ?? null}`);
    const after = await viewerApi.search(doc, word, { matchCase: false, wholeWord: false });
    step(`after: "${word}" found ${after.hits.length} times, on pages ${[...new Set(after.hits.map((h) => h.page + 1))].join(",")}`);
    const text = await viewerApi.pageText(doc, 0);
    step(`page 1 text starts: ${JSON.stringify(text.runs.map((r) => r.text).join(" ").slice(0, 120))}`);

    // Again: every page now has text.
    await palette("Recognize Text");
    await until(() => !!primary(), 3000);
    if (language && select()) {
      select()!.value = language;
      select()!.dispatchEvent(new Event("change", { bubbles: true }));
      await wait(200);
    }
    await until(() => primary()?.textContent === "Recognize Text", 3000);
    primary()!.click();
    await until(() => !dialog(), 60000);
    step(`second run: ${editor.notice}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runDigitalSign(folder: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const until = async (ok: () => boolean, ms: number) => {
    const end = performance.now() + ms;
    while (!ok() && performance.now() < end) await wait(100);
    return ok();
  };
  const bar = () => document.querySelector(".bar[role=status]")?.textContent?.replace(/\s+/g, " ").trim() ?? null;
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(600);
    const original = viewer.doc.id;
    step(`unsigned: bar ${JSON.stringify(bar())}`);

    let t = performance.now();
    const idPath = `${folder}/Smoke Tester.p12`;
    const made = await editApi.digitalIdCreate(idPath, "Smoke Tester", "smoke@example.com", "pass1234");
    step(`created ID in ${((performance.now() - t) / 1000).toFixed(1)}s: ${made.name}, self-signed ${made.selfSigned}, until ${made.validUntil}`);

    // The dialog remembers it and reads it with the password.
    await palette("Sign with Digital ID");
    const dialog = () => document.querySelector('[role="dialog"][aria-label="Sign with Digital ID"]');
    await until(() => !!dialog()?.querySelector(".id strong"), 3000);
    step(`dialog shows ID: ${dialog()?.querySelector(".id strong")?.textContent}`);
    const pw = dialog()!.querySelector<HTMLInputElement>('input[type="password"]')!;
    pw.value = "wrong";
    pw.dispatchEvent(new Event("input", { bubbles: true }));
    pw.dispatchEvent(new Event("change", { bubbles: true }));
    await until(() => !!dialog()?.querySelector(".error"), 5000);
    step(`wrong password: ${dialog()?.querySelector(".error")?.textContent}`);
    pw.value = "pass1234";
    pw.dispatchEvent(new Event("input", { bubbles: true }));
    pw.dispatchEvent(new Event("change", { bubbles: true }));
    await until(() => !!dialog()?.querySelector(".id .small"), 5000);
    step(`right password: ${dialog()?.querySelector(".id-text")?.textContent?.replace(/\s+/g, " ").trim()}; error ${dialog()?.querySelector(".error")?.textContent ?? "none"}`);
    [...dialog()!.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent === "Cancel")!.click();
    await wait(200);

    // Sign as the dialog does, then open the copy.
    const size = viewer.doc.pages[0]!;
    const out = `${folder}/signed.pdf`;
    t = performance.now();
    await editApi.signDocument(original, idPath, "pass1234", {
      page: 0,
      rect: { x: size.width - 256, y: size.height - 100, width: 220, height: 64 },
      reason: "Smoke test",
      location: "Here",
      contact: null,
    }, out);
    step(`signed in ${((performance.now() - t) / 1000).toFixed(1)}s`);
    await session.openPath(out);
    await until(() => viewer.doc?.id !== original, 5000);
    await until(() => !!bar(), 5000);
    step(`signed copy: tabs ${session.tabs.length}; bar ${JSON.stringify(bar())}`);
    const signed = viewer.doc!.id;
    let list = await editApi.signatures(signed);
    step(`signatures: ${list.map((s) => `${s.field} ${s.status} by ${s.signer} page ${s.page} reason ${s.reason} changedAfter ${s.changedAfter}`).join("; ")}`);
    document.querySelector<HTMLButtonElement>(".bar[role=status] button")!.click();
    await wait(200);
    const details = document.querySelector('[role="dialog"][aria-label="Signatures"]');
    step(`details: ${details?.querySelector("li")?.textContent?.replace(/\s+/g, " ").trim()}`);
    [...(details?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent === "Done")?.click();

    // Edit and save: the signature stays valid.
    editor.apply((await editApi.addAnnot(signed, 0, { kind: "note", at: { x: 100, y: 200 }, text: "After signing", color: "#ffcc00" })).state);
    await session.save();
    await until(() => !!bar()?.includes("changed"), 5000);
    list = await editApi.signatures(signed);
    step(`after save: ${list.map((s) => `${s.status} changedAfter ${s.changedAfter} ${s.problem ?? ""}`).join("; ")}; bar ${JSON.stringify(bar())}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runFields(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const until = async (ok: () => boolean, ms: number) => {
    const end = performance.now() + ms;
    while (!ok() && performance.now() < end) await wait(100);
    return ok();
  };
  const names = () => forms.fields.map((f) => `${f.name}:${f.kind}${f.options.length ? `[${f.options.join("|")}]` : ""}${f.value ? `=${f.value}` : ""}`).join(", ");
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(600);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "f", bubbles: true }));
    await tick();
    step(`tool: ${editor.tool}`);
    const layer = () => document.querySelector<HTMLDivElement>('.field-layer')!;
    await until(() => !!layer()?.classList.contains("active"), 3000);
    const at = (dx: number, dy: number) => {
      const r = layer().getBoundingClientRect();
      return { clientX: r.left + dx, clientY: r.top + dy, button: 0, pointerId: 1, bubbles: true };
    };
    const drag = async (x0: number, y0: number, x1: number, y1: number) => {
      layer().dispatchEvent(new PointerEvent("pointerdown", at(x0, y0)));
      layer().dispatchEvent(new PointerEvent("pointermove", at(x1, y1)));
      layer().dispatchEvent(new PointerEvent("pointerup", at(x1, y1)));
      await tick();
      await wait(50);
    };
    const popover = () => document.querySelector<HTMLElement>(".field-editor");
    const button = (label: string) => [...(popover()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent?.trim() === label);
    const typeInto = (el: HTMLInputElement | HTMLTextAreaElement, value: string) => {
      el.value = value;
      el.dispatchEvent(new Event("input", { bubbles: true }));
    };
    const settle = async (count: number) => {
      await until(() => forms.fields.length === count && !editor.busy, 5000);
      await wait(300);
    };

    // A dragged text field, renamed.
    await drag(80, 80, 320, 104);
    step(`popover: ${popover()?.getAttribute("aria-label")}; name ${popover()?.querySelector<HTMLInputElement>("input")?.value}`);
    typeInto(popover()!.querySelector<HTMLInputElement>('input[aria-label="Field name"]')!, "full_name");
    button("Add Field")!.click();
    await settle(1);
    step(`after text: ${names()}`);

    // A clicked checkbox and a dropdown.
    await drag(80, 140, 80, 140);
    button("Checkbox")!.click();
    await tick();
    button("Add Field")!.click();
    await settle(2);
    await drag(80, 190, 80, 190);
    button("Dropdown")!.click();
    await tick();
    typeInto(popover()!.querySelector<HTMLTextAreaElement>("textarea")!, "Small\nMedium\nLarge");
    await tick();
    button("Add Field")!.click();
    await settle(3);
    step(`after three: ${names()}`);

    // Filled as any form is.
    const doc = viewer.doc!.id;
    for (const [name, value] of [["full_name", { kind: "text", text: "Ada" }], ["Check1", { kind: "checked", checked: true }], ["Dropdown1", { kind: "choice", value: "Medium" }]] as const) {
      editor.apply((await formApi.setField(doc, name, value as never)).state);
    }
    await until(() => forms.fields.some((f) => f.value === "Medium"), 5000);
    step(`filled: ${names()}`);

    // Edited: the dropdown loses an option; then the checkbox is deleted.
    const box = (name: string) => document.querySelector<HTMLButtonElement>(`.field-layer button[aria-label="Field ${name}"]`);
    await until(() => !!box("Dropdown1"), 3000);
    box("Dropdown1")!.click();
    await tick();
    typeInto(popover()!.querySelector<HTMLTextAreaElement>("textarea")!, "Small\nLarge");
    await tick();
    button("Save")!.click();
    await until(() => forms.fields.some((f) => f.name === "Dropdown1" && f.options.length === 2), 5000);
    step(`edited: ${names()}`);
    await until(() => !!box("Check1"), 3000);
    box("Check1")!.click();
    await tick();
    button("Delete")!.click();
    await settle(2);
    step(`deleted: ${names()}`);
    await editor.undo();
    await settle(3);
    step(`undone: ${names()}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runPdfa(folder: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const until = async (ok: () => boolean, ms: number) => {
    const end = performance.now() + ms;
    while (!ok() && performance.now() < end) await wait(100);
    return ok();
  };
  const dialog = () => document.querySelector<HTMLElement>('[role="dialog"][aria-label="PDF/A Archive"]');
  const button = (label: string) => [...(dialog()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent?.trim() === label);
  const items = () => [...(dialog()?.querySelectorAll("li") ?? [])].map((li) => `${li.classList.contains("blocker") ? "✗" : "·"} ${li.textContent}`);
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(600);
    await palette("PDF/A Archive");
    await until(() => !!dialog()?.querySelector('[role="status"]'), 5000);
    step(`status: ${dialog()?.querySelector('[role="status"]')?.textContent?.trim().replace(/\s+/g, " ")}`);
    for (const i of items()) step(`  ${i}`);
    const convert = button("Convert to PDF/A");
    step(`convert enabled: ${!!convert && !convert.disabled}`);
    if (!convert || convert.disabled) return;
    const t = performance.now();
    convert.click();
    await until(() => !dialog() || !!dialog()?.querySelector(".error"), 30000);
    step(`converted in ${((performance.now() - t) / 1000).toFixed(1)}s: ${dialog()?.querySelector(".error")?.textContent ?? editor.notice}`);
    await wait(800);
    await palette("PDF/A Archive");
    await until(() => !!dialog()?.querySelector('[role="status"]'), 5000);
    step(`after: ${dialog()?.querySelector('[role="status"]')?.textContent?.trim()}; ${items().length} issues`);
    button("Done")?.click();
    await tick();
    const savePath = `${folder}/pdfa-copy.pdf`;
    const info = await editApi.saveAs(viewer.doc!.id, savePath);
    step(`saved as ${savePath}: ${info.pageCount} pages`);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "z", metaKey: true, ctrlKey: true, bubbles: true }));
    await wait(800);
    const back = await editApi.pdfaCheck(viewer.doc!.id);
    step(`after undo: claimed ${back.claimed}, ${back.issues.length} issues`);
  } catch (e) {
    step(`error: ${e}`);
  } finally {
    step("done");
  }
}

async function runCompare(other: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const until = async (ok: () => boolean, ms: number) => {
    const end = performance.now() + ms;
    while (!ok() && performance.now() < end) await wait(100);
    return ok();
  };
  const bar = () => document.querySelector<HTMLElement>('[role="region"][aria-label="Compare"]');
  const marks = () =>
    `left ${document.querySelectorAll(".change").length - document.querySelectorAll(".pane .change").length}, right ${document.querySelectorAll(".pane .change").length}`;
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(600);
    const left = viewer.doc.id;
    await session.openPath(other);
    await until(() => viewer.doc?.id !== left, 5000);
    const right = viewer.doc!.id;
    const removed = await pageApi.remove(right, [4]);
    await editor.apply(removed);
    const added = await contentApi.addText(right, 8, { x: 72, y: 60 }, "Reviewed by the committee", 11, "#c80000");
    await editor.apply(added.state);
    step(`edited the copy: ${viewer.doc!.pageCount} pages`);
    await session.activate(left);
    await wait(500);

    const t = performance.now();
    await palette("Compare Documents");
    step(`beside: ${session.beside === right}`);
    await until(() => !compare.running && !!compare.result, 60000);
    step(`compared in ${((performance.now() - t) / 1000).toFixed(1)}s: ${compare.result?.changes.length} changes; bar: ${bar()?.querySelector('[role="status"]')?.textContent}`);
    for (let i = 0; i < (compare.result?.changes.length ?? 0); i++) {
      compare.select(i);
      await wait(900);
      step(`  ${i + 1}: ${describe(compare.current!)} · left page ${viewer.currentPage + 1} · marks ${marks()}`);
    }
    // Keyboard stepping wraps round.
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", altKey: true, bubbles: true }));
    await tick();
    step(`⌥↓ → ${compare.index + 1}`);

    // An edit makes it stale; Compare Again catches up.
    const more = await contentApi.addText(left, 0, { x: 72, y: 40 }, "Draft", 11, "#000000");
    await editor.apply(more.state);
    await tick();
    const again = [...(bar()?.querySelectorAll("button") ?? [])].find((b) => b.textContent === "Compare Again");
    step(`stale: ${compare.stale}, button: ${!!again}`);
    again?.click();
    await until(() => !compare.running && !compare.stale, 60000);
    step(`again: ${compare.result?.changes.map((c) => describe(c)).join(" | ")}`);
    compare.clear();
    await tick();
    step(`closed: bar ${!!bar()}, marks ${document.querySelectorAll(".change").length}`);
  } catch (e) {
    step(`error: ${e}`);
  } finally {
    step("done");
  }
}

async function runA11y(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const until = async (ok: () => boolean, ms: number) => {
    const end = performance.now() + ms;
    while (!ok() && performance.now() < end) await wait(100);
    return ok();
  };
  const key = (el: Element, k: string, opts: KeyboardEventInit = {}) =>
    el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...opts }));
  const unnamed = () =>
    [...document.querySelectorAll<HTMLElement>('button, [role="button"], [role="radio"], input, select, textarea')]
      .filter((el) => el.offsetParent !== null || el.getClientRects().length)
      .filter((el) => {
        const name = el.getAttribute("aria-label") ?? el.getAttribute("aria-labelledby") ?? el.textContent?.trim() ?? "";
        const labelled = el.closest("label") !== null || (el.id && document.querySelector(`label[for="${el.id}"]`));
        return !name && !labelled && (el as HTMLInputElement).type !== "hidden";
      })
      .map((el) => el.outerHTML.slice(0, 90));
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(800);
    const doc = viewer.doc.id;

    // High contrast.
    const textColor = () => getComputedStyle(document.documentElement).getPropertyValue("--text").trim();
    const before = textColor();
    await palette("Turn High Contrast On");
    step(`contrast: class ${document.documentElement.classList.contains("high-contrast")}, --text ${before} → ${textColor()}, said "${announcer.message}"`);
    await palette("Turn High Contrast Off");
    step(`contrast off: ${!document.documentElement.classList.contains("high-contrast")}, mode ${contrast.mode}`);

    // A note, reached with the keyboard.
    const added = await editApi.addAnnot(doc, 0, { kind: "note", at: { x: 300, y: 600 }, text: "Check the totals", color: "#ffd400" });
    await editor.apply(added.state);
    await editor.load(0);
    await wait(500);
    const box = () => document.querySelector<HTMLElement>('.page[data-page="1"] .annot-layer [role="button"][tabindex="0"]');
    await until(() => !!box(), 3000);
    const b = box()!;
    b.focus();
    await tick();
    step(`focused: "${b.getAttribute("aria-label")}", selected ${editor.selected?.index === added.value}, focus inside ${document.activeElement === b}`);
    const rectOf = () => editor.annots.get(0)?.annotations.find((a) => a.index === added.value)?.rect;
    const r0 = rectOf()!;
    key(b, "ArrowRight", { shiftKey: true });
    key(b, "ArrowRight", { shiftKey: true });
    key(b, "ArrowDown");
    await wait(1200);
    const r1 = rectOf()!;
    step(`moved by ${(r1.left - r0.left).toFixed(1)}, ${(r1.top - r0.top).toFixed(1)} (want 20, -1); one undo step: ${editor.docState?.canUndo}; said "${announcer.message}"; still focused ${document.activeElement?.getAttribute("role") === "button"}`);
    key(document.activeElement ?? b, "Delete");
    await wait(800);
    step(`deleted: ${!editor.annots.get(0)?.annotations.some((a) => a.index === added.value)}`);

    // A page object, with the Edit Content tool.
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "e", bubbles: true }));
    await wait(1200);
    const obj = document.querySelector<HTMLElement>('.page[data-page="1"] .content-layer [role="button"]');
    if (obj) {
      obj.focus();
      const label = obj.getAttribute("aria-label");
      const left = obj.getBoundingClientRect().left;
      key(obj, "ArrowRight", { shiftKey: true });
      await wait(1500);
      const again = document.querySelector<HTMLElement>('.page[data-page="1"] .content-layer [role="button"]');
      step(`object "${label}" moved ${((again?.getBoundingClientRect().left ?? left) - left).toFixed(0)} px right; undo ${editor.docState?.canUndo}; still focused ${document.activeElement?.closest(".content-layer") !== null}`);
    } else step("no page object on page 1");
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));

    // Radio groups follow the arrow keys.
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "h", bubbles: true }));
    await wait(400);
    const radios = [...document.querySelectorAll<HTMLElement>('[aria-label="Markup style"] [role="radio"]')];
    const first = editor.tool;
    radios.find((r) => r.getAttribute("aria-checked") === "true")?.focus();
    key(document.activeElement!, "ArrowRight");
    await tick();
    step(`radio: ${first} → ${editor.tool}; tab stops ${radios.filter((r) => r.tabIndex === 0).length} of ${radios.length}`);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "v", bubbles: true }));
    await wait(300);
    step(`page label: ${document.querySelector('.page[data-page="1"]')?.getAttribute("aria-label")}; unnamed controls: ${JSON.stringify(unnamed())}`);
  } catch (e) {
    step(`error: ${e}`);
  } finally {
    step("done");
  }
}

/** English text still shown while the interface is in French: visible text,
 * names and tooltips that have a translation but were not passed through t(). */
/** English strings still shown in `root`, for the language now in use. */
function untranslated(root: ParentNode): string[] {
  const dict = i18n.dictionary;
  const translation = (k: string) => {
    const e = dict[k];
    return typeof e === "string" ? e : e?.other;
  };
  const english = new Set(Object.keys(dict).filter((k) => translation(k) !== k && !k.includes("{") && /[a-z]{3}/.test(k)));
  const found = new Set<string>();
  const walker = document.createTreeWalker(root as Node, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const text = n.textContent?.trim() ?? "";
    if (english.has(text) && (n.parentElement?.offsetParent ?? null) !== null) found.add(text);
  }
  for (const el of root.querySelectorAll<HTMLElement>("[aria-label], [title], [placeholder]")) {
    for (const name of ["aria-label", "title", "placeholder"]) {
      const v = el.getAttribute(name)?.replace(/\s*\(.*\)$/, "").trim();
      if (v && english.has(v)) found.add(`${name}=${v}`);
    }
  }
  return [...found];
}

/** Visible controls in `root` whose text is cut off. */
function clipped(root: ParentNode): string[] {
  const out: string[] = [];
  for (const el of root.querySelectorAll<HTMLElement>("button, label, legend, h1, h2, .title, .hint, option, th, [role=tab], [role=menuitem]")) {
    if (el.offsetParent === null || !el.textContent?.trim()) continue;
    const style = getComputedStyle(el);
    const hides = style.overflow !== "visible" || style.textOverflow === "ellipsis";
    if (hides && (el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 2)) {
      out.push(el.textContent.trim().slice(0, 40));
    }
  }
  return out;
}

/** Switches to `code`, checks the window and three dialogs for English left
 * over and cut-off text, checks plurals, numbers and engine errors, then
 * switches back to English. */
async function runLanguage(log: Log, code: string) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const dialog = (name: string) => document.querySelector<HTMLElement>(`[role="dialog"][aria-label="${name}"]`);
  const close = () => window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  const check = (where: string, root: ParentNode) =>
    step(`${where}: untranslated ${JSON.stringify(untranslated(root))}, clipped ${JSON.stringify(clipped(root))}`);
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(600);
    // The palette finds each language by its own name.
    await palette(i18n.name(code));
    await wait(300);
    step(`locale ${i18n.locale}, lang ${document.documentElement.lang}, dir ${document.documentElement.dir}, saved ${localStorage.getItem("feuillet.locale")}`);
    if (i18n.locale !== code) throw new Error(`the palette did not switch to ${code}`);
    step(`toolbar: ${[...document.querySelectorAll(".toolbar [aria-label]")].slice(0, 6).map((e) => e.getAttribute("aria-label")).join(" | ")}`);
    check("window", document);

    await palette(t("PDF/A Archive"));
    const pdfa = dialog(t("PDF/A Archive"));
    step(`PDF/A dialog: ${!!pdfa}`);
    if (pdfa) {
      for (let i = 0; i < 100 && !pdfa.querySelector("li, .ok, .error"); i++) await wait(100);
      step(`PDF/A text: ${pdfa.textContent?.replace(/\s+/g, " ").trim().slice(0, 200)}`);
      check("PDF/A", pdfa);
      close();
      await wait(300);
    }
    await palette(t("Document Info"));
    const info = dialog(t("Document info"));
    step(`info: ${info?.querySelector("dl")?.textContent?.replace(/\s+/g, " ").trim().slice(0, 160)}`);
    if (info) check("info", info);
    close();
    await wait(300);
    await palette(t("Print…"));
    const print = dialog(t("Print"));
    if (print) check("print", print);
    close();
    await wait(300);
    await palette(t("Headers, Footers & Watermark…"));
    const marks = dialog(t("Headers, footers and watermark"));
    if (marks) check("marks", marks);
    close();
    await wait(300);

    const { tn, num } = await import("./i18n.svelte");
    step(`plurals: ${[0, 1, 2, 5, 22, 1450].map((n) => tn(n, "{n} character", "{n} characters")).join(" / ")}`);
    step(`range error: ${(await import("./ranges")).parsePageRanges("9-2", 3)}`);
    const { errorMessage } = await import("./api");
    step(`numbers: ${t("{size} point", { size: 11.7 })} / ${t("{size} MB", { size: num(2.5, 1, true) })}`);
    step(`engine error: ${errorMessage({ kind: "unremovable", message: "x", params: { reason: "characters", count: 3 } })} | ${errorMessage({ kind: "pageOutOfRange", message: "x", params: { page: 9, count: 3 } })}`);

    await palette("English");
    await wait(300);
    step(`back: locale ${i18n.locale}, lang ${document.documentElement.lang}, toolbar ${document.querySelector(".toolbar [aria-label]")?.getAttribute("aria-label")}`);
    localStorage.removeItem("feuillet.locale");
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

/** Reports how the file opened: pages, the notice shown (such as a repair),
 * and whether the first page drew. */
async function runOpened(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  try {
    while (!viewer.doc) await wait(100);
    await wait(1500);
    const img = document.querySelector<HTMLImageElement>('[data-page="1"] img');
    step(`pages ${viewer.doc.pageCount}, repaired ${viewer.doc.repaired}, notice: ${editor.notice ?? "none"}; page 1 image ${!!img?.complete && (img?.naturalWidth ?? 0) > 0}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

/** Dark and sepia pages from the palette: the page images are fetched
 * again in the new colours, and the choice is remembered. */
async function runColors(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const corner = async () => {
    // Wait for the page's image to follow the setting.
    let img: HTMLImageElement | null = null;
    for (let i = 0; i < 100; i++) {
      img = [...document.querySelectorAll<HTMLImageElement>('[data-page="1"] img')].pop() ?? null;
      const want = reading.colors === "normal" ? !img?.src.includes("colors=") : img?.src.includes(`colors=${reading.colors}`);
      if (img && want && img.complete && img.naturalWidth > 0) break;
      await wait(100);
    }
    const blob = await (await fetch(img!.src)).blob();
    const bitmap = await createImageBitmap(blob);
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    const ctx = canvas.getContext("2d")!;
    ctx.drawImage(bitmap, 0, 0);
    const [r, g, b] = ctx.getImageData(2, 2, 1, 1).data;
    return `${img!.src.match(/colors=\w+/)?.[0] ?? "no colors"} corner rgb(${r}, ${g}, ${b})`;
  };
  const choose = async (label: string) => {
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true, ctrlKey: true, bubbles: true }));
    await tick();
    const pal = document.querySelector<HTMLInputElement>(".palette input")!;
    pal.value = label;
    pal.dispatchEvent(new Event("input", { bubbles: true }));
    await tick();
    const option = [...document.querySelectorAll<HTMLElement>(".palette [role=option]")].find((o) => o.textContent?.includes(label));
    if (!option) throw new Error(`no palette entry "${label}"`);
    option.click();
    await tick();
  };
  try {
    while (!viewer.doc) await wait(100);
    await wait(1000);
    step(`normal: ${await corner()}`);
    await choose("Dark Pages");
    step(`dark: ${await corner()}; saved ${localStorage.getItem("feuillet.pageColors")}; announced "${announcer.message}"`);
    await choose("Sepia Pages");
    step(`sepia: ${await corner()}; thumbnail ${document.querySelector<HTMLImageElement>(".thumbs img")?.src.includes("colors=sepia") ?? "not shown"}`);
    await choose("Normal Pages");
    step(`normal again: ${await corner()}; saved ${localStorage.getItem("feuillet.pageColors")}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

/** The Files tab. `folder` holds table.csv, run.sh and inner.pdf to attach;
 * saved copies go into folder/out. Nothing opens outside Feuillet: the PDF
 * opens in a tab and the script is refused. */
async function runAttachments(log: Log, folder: string) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const rows = () =>
    [...document.querySelectorAll<HTMLElement>(".attachments li")].map(
      (li) => `${li.querySelector(".name")?.textContent?.trim()} [${li.querySelector(".meta")?.textContent?.replace(/\s+/g, " ").trim()}]`,
    );
  const settle = async () => {
    await tick();
    await wait(400);
  };
  try {
    while (!viewer.doc) await wait(100);
    await wait(800);
    const doc = viewer.doc.id;
    const tab = [...document.querySelectorAll<HTMLElement>(".sidebar [role=tab]")].find((b) => b.textContent?.trim() === "Files");
    if (!tab) throw new Error("no Files tab");
    tab.click();
    await settle();
    step(`Files tab: "${document.querySelector(".attachments .empty")?.textContent?.trim() ?? rows().join(" | ")}"`);

    for (const name of ["table.csv", "run.sh", "inner.pdf", "table.csv"]) {
      const added = await attachmentApi.add(doc, `${folder}/${name}`);
      await editor.apply(added.state);
    }
    await settle();
    step(`attached 4: ${rows().join(" | ")}; dirty ${editor.docState?.dirty}`);

    const list = await attachmentApi.list(doc);
    const script = list.find((a) => a.name === "run.sh")!;
    const refused = await attachmentApi.open(doc, script.index);
    step(`open run.sh: ${refused.kind}`);

    const tabsBefore = session.tabs.length;
    const li = [...document.querySelectorAll<HTMLElement>(".attachments li")].find((l) => l.querySelector(".name")?.textContent?.trim() === "inner.pdf")!;
    li.querySelector<HTMLButtonElement>(".actions button")!.click();
    for (let i = 0; i < 50 && session.tabs.length === tabsBefore; i++) await wait(100);
    const opened = session.doc;
    await wait(500);
    const recent = await recentApi.list();
    step(`open inner.pdf: tabs ${tabsBefore} → ${session.tabs.length}, now showing ${opened?.fileName} (${opened?.pageCount} pages), in recent files ${recent.some((r) => r.path === opened?.path)}`);
    await session.activate(doc);
    await settle();
    // Switching documents puts the sidebar back on its first tab.
    [...document.querySelectorAll<HTMLElement>(".sidebar [role=tab]")].find((b) => b.textContent?.trim() === "Files")!.click();
    await settle();

    for (const a of await attachmentApi.list(doc)) await attachmentApi.save(doc, a.index, `${folder}/out/${a.name}`);
    step(`saved ${list.length} into out/`);

    const before = rows().length;
    const last = [...document.querySelectorAll<HTMLElement>(".attachments li")].pop()!;
    const removedName = last.querySelector(".name")?.textContent?.trim();
    [...last.querySelectorAll<HTMLButtonElement>(".actions button")].pop()!.click();
    for (let i = 0; i < 30 && rows().length === before; i++) await wait(100);
    step(`Remove ${removedName}: ${before} → ${rows().length} rows`);
    await editor.undo();
    await settle();
    step(`undo: ${rows().length} rows, ${removedName} back ${rows().some((r) => r.startsWith(`${removedName} `))}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

/** Two-page views from the palette: where pages sit, which stay on screen,
 * fitting a spread, and keeping the page. */
async function runSpreads(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const choose = async (label: string) => {
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true, ctrlKey: true, bubbles: true }));
    await tick();
    const pal = document.querySelector<HTMLInputElement>(".palette input")!;
    pal.value = label;
    pal.dispatchEvent(new Event("input", { bubbles: true }));
    await tick();
    const option = [...document.querySelectorAll<HTMLElement>(".palette [role=option]")].find((o) => o.textContent?.trim().endsWith(label));
    if (!option) throw new Error(`no palette entry "${label}"`);
    option.click();
    await tick();
    await wait(800);
  };
  /** Page n (1-based) as left..right @ top, from the DOM. */
  const box = (n: number) => {
    const el = document.querySelector<HTMLElement>(`[data-page="${n}"]`);
    if (!el) return "not in DOM";
    const r = el.getBoundingClientRect();
    return `${Math.round(r.left)}..${Math.round(r.right)}@${Math.round(r.top)}`;
  };
  const loaded = (n: number) => {
    const img = [...document.querySelectorAll<HTMLImageElement>(`[data-page="${n}"] img`)].pop();
    return !!img && img.complete && img.naturalWidth > 0;
  };
  const scroller = () => viewer.scroller!;
  try {
    while (!viewer.doc) await wait(100);
    await wait(1000);
    viewer.goToPage(9);
    await wait(500);
    step(`single: current page ${viewer.currentPage + 1}; page 10 ${box(10)}, page 11 ${box(11)}`);
    await choose("Two Pages, Cover Alone");
    await wait(1000);
    const spine = scroller().getBoundingClientRect().left + scroller().clientWidth / 2;
    step(`two pages, cover alone: spreads ${viewer.spreads}, current page ${viewer.currentPage + 1}, spine at ${Math.round(spine)}; page 10 ${box(10)}, page 11 ${box(11)}; both drawn ${loaded(10) && loaded(11)}; scroll width ${scroller().scrollWidth} in ${scroller().clientWidth}`);
    viewer.goToPage(0);
    await wait(800);
    step(`cover: page 1 ${box(1)} (right of the spine ${document.querySelector<HTMLElement>('[data-page="1"]')!.getBoundingClientRect().left >= spine}); pages 2 and 3 ${box(2)} ${box(3)}`);
    await choose("Two Pages");
    viewer.goToPage(0);
    await wait(800);
    step(`two pages: pages 1 and 2 ${box(1)} ${box(2)}, page 3 ${box(3)}`);
    // Scrolled so a row's top is above the window: both its pages stay drawn.
    const l = viewer.layout;
    scroller().scrollTop = l.tops[20]! + l.heights[20]! / 2;
    await wait(1500);
    step(`halfway down pages 21-22: current page ${viewer.currentPage + 1}, both drawn ${loaded(21) && loaded(22)}`);
    await choose("Fit Page");
    step(`fit page: zoom ${Math.round(viewer.zoom * 100)}%, spread ${box(21)} ${box(22)} in ${scroller().clientWidth}×${scroller().clientHeight}`);
    await choose("Single Page");
    step(`single again: current page ${viewer.currentPage + 1}, saved ${localStorage.getItem("feuillet.spreads")}; page 21 ${box(21)}, page 22 ${box(22)}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

/** Presentation from the palette: clicker and keyboard keys, blacking out,
 * the fitted image, leaving at the page shown; then full screen on and off. */
async function runPresent(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const press = async (key: string, shiftKey = false) => {
    window.dispatchEvent(new KeyboardEvent("keydown", { key, shiftKey, bubbles: true, cancelable: true }));
    await tick();
  };
  const palette = async (label: string) => {
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true, ctrlKey: true, bubbles: true }));
    await tick();
    const pal = document.querySelector<HTMLInputElement>(".palette input")!;
    pal.value = label;
    pal.dispatchEvent(new Event("input", { bubbles: true }));
    await tick();
    const option = [...document.querySelectorAll<HTMLElement>(".palette [role=option]")].find((o) => o.textContent?.includes(label));
    if (!option) throw new Error(`no palette entry "${label}"`);
    option.click();
    await tick();
  };
  const shown = async () => {
    let img: HTMLImageElement | null = null;
    for (let i = 0; i < 100; i++) {
      img = document.querySelector<HTMLImageElement>(".presentation img");
      if (img?.complete && img.naturalWidth > 0) break;
      await wait(100);
    }
    if (!img) return "no image";
    const r = img.getBoundingClientRect();
    const fits = r.width <= window.innerWidth + 1 && r.height <= window.innerHeight + 1;
    const fills = Math.abs(r.width - window.innerWidth) < 2 || Math.abs(r.height - window.innerHeight) < 2;
    return `page ${presentation.page + 1}, image ${img.naturalWidth}×${img.naturalHeight} shown ${Math.round(r.width)}×${Math.round(r.height)} in ${window.innerWidth}×${window.innerHeight} (fits ${fits}, fills a side ${fills})`;
  };
  try {
    while (!viewer.doc) await wait(100);
    await wait(1000);
    // Full screen needs the app in front, which a scripted run started from
    // a terminal is not; runs granted set-focus (see README) bring it forward.
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().setFocus();
      await wait(500);
      step(`window in front: ${await getCurrentWindow().isFocused()}`);
    } catch {
      step("window not brought forward: full screen may not hold");
    }
    viewer.goToPage(4);
    await wait(300);
    await palette("Present");
    await wait(1500);
    step(`presenting ${presentation.active}, covers the screen ${window.innerWidth === screen.width && window.innerHeight === screen.height}, overlay ${!!document.querySelector(".presentation")}; ${await shown()}`);
    await press("PageDown");
    await press("PageDown");
    await press(" ");
    step(`after Page Down ×2 and space: page ${presentation.page + 1}`);
    await press("ArrowLeft");
    await press(" ", true);
    step(`after ← and ⇧space: page ${presentation.page + 1}; ${await shown()}`);
    await press("End");
    const end = presentation.page + 1;
    await press("PageDown");
    step(`End: page ${end}; Page Down past the end: page ${presentation.page + 1}`);
    await press("Home");
    await press("b");
    step(`Home: page ${presentation.page + 1}; b: blank ${presentation.blank}, image ${!!document.querySelector(".presentation img")}`);
    await press("PageDown");
    step(`Page Down while blank: blank ${presentation.blank}, page ${presentation.page + 1}`);
    document.querySelector<HTMLElement>(".presentation")!.dispatchEvent(new MouseEvent("click", { bubbles: true, button: 0 }));
    await tick();
    step(`click: page ${presentation.page + 1}; tool keys ignored: tool ${editor.tool} after "h"`);
    await press("h");
    await press("Escape");
    await wait(1500);
    step(`Escape: presenting ${presentation.active}, window back to ${window.innerWidth}×${window.innerHeight}, viewer on page ${viewer.currentPage + 1}, tool ${editor.tool}`);
    // The floating toolbar, with the full screen state set directly.
    const chrome = document.querySelector<HTMLElement>(".chrome")!;
    // Measured without the slide, which a window in the background may not animate.
    chrome.style.transition = "none";
    const top = () =>
      `${Math.round(chrome.getBoundingClientRect().bottom)}${chrome.classList.contains("revealed") ? " revealed" : ""}${chrome.matches(":focus-within") ? " focus" : ""}`;
    const move = async (y: number) => {
      window.dispatchEvent(new MouseEvent("mousemove", { clientX: 300, clientY: y, bubbles: true }));
      await tick();
      await wait(300);
    };
    presentation.fullscreen = true;
    await tick();
    await wait(300);
    const viewerTop = Math.round(document.querySelector<HTMLElement>(".main")!.getBoundingClientRect().top);
    const hidden = top();
    await move(2);
    const shownAt = top();
    await move(400);
    const hiddenAgain = top();
    chrome.querySelector<HTMLElement>("button")?.focus();
    await wait(300);
    // :focus-within needs the window focused, which a background run is not.
    const focused = `${top()} (focus in the toolbar ${chrome.contains(document.activeElement)}, window focused ${document.hasFocus()})`;
    (document.activeElement as HTMLElement | null)?.blur();
    presentation.fullscreen = false;
    chrome.style.transition = "";
    await tick();
    step(`full screen toolbar: bottom edge ${hidden} hidden, ${shownAt} at the top edge, ${hiddenAgain} away, ${focused} with focus; pages start at ${viewerTop}`);
    // Ordinary full screen holds only with the app in front (see above).
    await palette("Enter Full Screen");
    await wait(1500);
    const full = presentation.fullscreen;
    if (full) await palette("Exit Full Screen");
    await wait(1500);
    step(`Enter Full Screen from the palette: ${full ? "entered, then left" : "not held (app not in front)"}; full screen now ${presentation.fullscreen}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

/** The updater against the endpoint the run was configured with: finds the
 * newer version, downloads its archive (which checks the signature against
 * the public key) and stops before installing anything. */
async function runUpdates(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  try {
    const { check } = await import("@tauri-apps/plugin-updater");
    const update = await check();
    step(`check: ${update ? `version ${update.version} (running ${update.currentVersion})` : "none"}`);
    if (update) {
      let bytes = 0;
      await update.download((e) => {
        if (e.event === "Progress") bytes += e.data.chunkLength;
      });
      step(`downloaded ${bytes} bytes; signature accepted`);
    }
    // The palette entry is there, in both languages.
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true, ctrlKey: true, bubbles: true }));
    await tick();
    const pal = document.querySelector<HTMLInputElement>(".palette input")!;
    pal.value = "updates";
    pal.dispatchEvent(new Event("input", { bubbles: true }));
    await tick();
    step(`palette: ${[...document.querySelectorAll(".palette [role=option]")].map((o) => o.textContent?.trim()).join(" | ")}`);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.message : String(err)}`);
  }
}

async function runSpeech(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const at = () => (speech.spot ? `p${speech.spot.page + 1}w${speech.spot.word}` : "none");
  const key = (init: KeyboardEventInit) => window.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, ...init }));
  /** Spots seen over `ms`. */
  const watch = async (ms: number) => {
    const seen: string[] = [];
    const end = performance.now() + ms;
    while (performance.now() < end) {
      const s = at();
      if (seen[seen.length - 1] !== s) seen.push(s);
      await wait(50);
    }
    return seen;
  };
  try {
    while (!viewer.doc) await wait(100);
    await wait(1000);
    if (!speech.available) throw new Error("no speech synthesis in this web view");
    for (let i = 0; i < 30 && speech.voices.length === 0; i++) await wait(100);
    const langs = new Set(speech.voices.map((v) => v.lang));
    step(`voices: ${speech.voices.length} in ${langs.size} languages; default ${speech.voices.find((v) => v.default)?.name ?? "none"}`);
    if (speech.voices.length === 0) throw new Error("no voices");
    speech.volume = 0;

    viewer.goToPage(1);
    await wait(600);
    key({ key: "U", metaKey: true, ctrlKey: true, shiftKey: true });
    await wait(300);
    step(`shortcut: bar ${!!document.querySelector('[role=toolbar][aria-label="Read Aloud"]')}`);
    const first = await watch(3000);
    const mark = document.querySelector<HTMLElement>(`[data-page="${(speech.spot?.page ?? 0) + 1}"] .word`);
    step(`reading: ${first.join(" ")}; highlight ${mark ? `${Math.round(mark.offsetWidth)}×${Math.round(mark.offsetHeight)}` : "missing"}`);
    if (first.length < 4) throw new Error("the highlight did not move word by word");

    speech.pause();
    const held = await watch(1200);
    step(`paused: ${held.join(" ")} (${speech.paused ? "paused" : "not paused"})`);
    speech.resume();
    const again = await watch(1500);
    step(`resumed: ${again.join(" ")}`);

    // Scrolled away, the view stays put; a click on a word of page 3 moves
    // reading there.
    viewer.goToPage(2);
    await wait(1200);
    step(`scrolled to page 3 while reading page ${(speech.spot?.page ?? 0) + 1}: view stays on page ${viewer.currentPage + 1}`);
    if (viewer.currentPage !== 2) throw new Error("the view jumped back to the reading");
    await wait(800);
    const words = await speech.pageWords(2);
    const target = Math.min(12, words.length - 1);
    const pageEl = document.querySelector<HTMLElement>('[data-page="3"]')!;
    const box = pageEl.getBoundingClientRect();
    const w = words[target]!.rect;
    const scale = viewer.layout.scale;
    const x = box.left + (w.x + w.width / 2) * scale;
    const y = box.top + (w.y + w.height / 2) * scale;
    window.getSelection()?.removeAllRanges();
    (document.elementFromPoint(x, y) ?? pageEl).dispatchEvent(
      new MouseEvent("click", { bubbles: true, clientX: x, clientY: y, button: 0 }),
    );
    const clicked = await watch(1500);
    step(`clicked "${words[target]!.text}" (p3w${target}): ${clicked.join(" ")}`);
    if (!clicked.some((s) => s.startsWith(`p3w${target}`) || s.startsWith("p3w1"))) throw new Error("the click did not move reading");

    // Speed: reading goes on from the same word.
    const before = at();
    speech.setRate(1.5);
    await wait(800);
    step(`speed 1.5: from ${before} to ${at()}; saved ${localStorage.getItem("feuillet.speechRate")}`);
    speech.setRate(1);

    // A selection of a few words is read to its end, then reading stops.
    speech.stop();
    viewer.goToPage(0);
    await wait(800);
    const spans = [...document.querySelectorAll<HTMLElement>('[data-page="1"] .text-layer span:not(.sep)')];
    const range = document.createRange();
    range.setStart(spans[0]!.firstChild!, 0);
    range.setEnd(spans[0]!.firstChild!, spans[0]!.textContent!.length);
    window.getSelection()!.removeAllRanges();
    window.getSelection()!.addRange(range);
    await speech.readSelectionOrPage();
    const sel = await watch(8000);
    step(`selection "${spans[0]!.textContent}": ${sel.join(" ")}; speaking ${speech.speaking}`);
    if (speech.speaking) throw new Error("reading the selection did not stop at its end");
    window.getSelection()!.removeAllRanges();

    await speech.read({ page: 0, word: 0 });
    await wait(500);
    key({ key: "Escape" });
    await wait(300);
    step(`escape: active ${speech.active}, bar ${!!document.querySelector('[role=toolbar][aria-label="Read Aloud"]')}, speaking ${speechSynthesis.speaking}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runProtect(log: Log, savePath: string) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const dialog = () => document.querySelector<HTMLElement>('[aria-label="Password Protection"]');
  const fill = (label: string, value: string) => {
    const input = dialog()!.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`);
    if (!input) throw new Error(`no field "${label}"`);
    input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const tickBox = (text: string, on: boolean) => {
    const label = [...dialog()!.querySelectorAll("label")].find((l) => l.textContent?.trim() === text);
    const box = label?.querySelector<HTMLInputElement>("input[type=checkbox]");
    if (!box) throw new Error(`no checkbox "${text}"`);
    if (box.checked !== on) box.click();
  };
  const button = (text: string) => {
    const b = [...dialog()!.querySelectorAll<HTMLButtonElement>("button")].find((x) => x.textContent?.trim() === text);
    if (!b) throw new Error(`no button "${text}"`);
    return b;
  };
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(800);
    await palette("Password Protection");
    await wait(600);
    step(`dialog: ${dialog()?.querySelector(".lede")?.textContent?.trim()}`);
    tickBox("Require a password to open", true);
    await tick();
    fill("Open password", "smoke-open");
    fill("Open password again", "smoke-opex");
    await tick();
    step(`mismatch: Protect ${button("Protect").disabled ? "disabled" : "enabled"}; ${dialog()!.querySelector(".problem")?.textContent}`);
    fill("Open password again", "smoke-open");
    tickBox("Limit printing, copying and changes", true);
    await tick();
    fill("Permissions password", "smoke-owner");
    fill("Permissions password again", "smoke-owner");
    tickBox("Allow printing", false);
    await tick();
    button("Protect").click();
    await wait(800);
    await editor.settle();
    step(`chosen: dialog ${!!dialog()}, dirty ${editor.docState?.dirty}, notice "${editor.notice}"`);
    const info = await editApi.saveAs(viewer.doc!.id, savePath);
    step(`saved as ${info.fileName}`);

    // Reopened: the password prompt comes up, then the file opens.
    await session.openPath(savePath);
    await wait(500);
    step(`reopen asks for a password: ${!!session.password}`);
    await session.openPath(savePath, "smoke-open");
    await wait(800);
    const s = await securityApi.security(viewer.doc!.id);
    step(`reopened with the password: ${s.method}, open password ${s.openPassword}, print ${s.allowed.print}, copy ${s.allowed.copy}, can change ${s.canChange}`);
    if (!s.encrypted || s.allowed.print || s.canChange) throw new Error("the protection did not hold");

    await palette("Password Protection");
    await wait(600);
    fill("Permissions password", "smoke-owner");
    await tick();
    button("Unlock").click();
    await wait(800);
    button("Remove Protection").click();
    await wait(800);
    await editor.settle();
    await editApi.save(viewer.doc!.id);
    const after = await securityApi.security(viewer.doc!.id);
    step(`removed and saved: encrypted ${after.encrypted}, pending ${after.pending}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runCrop(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const size = (i: number) => {
    const p = session.doc!.pages[i]!;
    return `${Math.round(p.width)}×${Math.round(p.height)}`;
  };
  const sizes = () => [0, 1, 2, 3].map(size).join(" ");
  const bar = () => document.querySelector<HTMLElement>('[role=toolbar][aria-label="Crop Pages"]');
  const button = (text: string) => {
    const b = [...bar()!.querySelectorAll<HTMLButtonElement>("button")].find((x) => x.textContent?.trim() === text);
    if (!b) throw new Error(`no button "${text}"`);
    return b;
  };
  const settle = async () => {
    await wait(300);
    await editor.settle();
    await wait(500);
  };
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(800);
    const original = sizes();
    step(`pages 1-4: ${original}`);
    await palette("Crop Pages");
    await wait(800);
    const box = document.querySelector<HTMLElement>(".crop .box");
    const r0 = { ...crop.rect };
    step(`bar ${!!bar()}, box ${!!box} on page ${crop.page + 1}: ${Math.round(r0.width)}×${Math.round(r0.height)} at ${Math.round(r0.x)},${Math.round(r0.y)} (starts at the content)`);

    // Drag the bottom-right handle 40 points up and left.
    const grip = box!.querySelector<HTMLElement>(".grip.se")!;
    const g = grip.getBoundingClientRect();
    const scale = viewer.layout.scale;
    const at = (dx: number, dy: number) => ({ clientX: g.left + 5 + dx * scale, clientY: g.top + 5 + dy * scale, bubbles: true, button: 0, pointerId: 1 });
    grip.dispatchEvent(new PointerEvent("pointerdown", at(0, 0)));
    const layer = document.querySelector<HTMLElement>(".crop")!;
    layer.dispatchEvent(new PointerEvent("pointermove", at(-20, -20)));
    layer.dispatchEvent(new PointerEvent("pointermove", at(-40, -40)));
    layer.dispatchEvent(new PointerEvent("pointerup", at(-40, -40)));
    await tick();
    step(`resized by the handle: ${Math.round(crop.rect.width)}×${Math.round(crop.rect.height)} (was ${Math.round(r0.width)}×${Math.round(r0.height)})`);
    const want = `${Math.round(crop.rect.width)}×${Math.round(crop.rect.height)}`;
    button("Crop").click();
    await settle();
    step(`cropped this page: ${sizes()}; bar ${!!bar()}; "${editor.notice}"`);
    if (size(0) !== want || size(1) !== original.split(" ")[1]) throw new Error("only page 1 should be cropped to the box");

    // The same box on pages 2-3.
    await crop.start(0);
    await wait(500);
    crop.scope = "range";
    crop.range = "2-3";
    await tick();
    button("Crop").click();
    await settle();
    step(`cropped pages 2-3 with the starting box: ${sizes()}`);
    if (size(1) === original.split(" ")[1] || size(3) !== original.split(" ")[3]) throw new Error("pages 2-3, and only they, should be cropped");
    const t0 = performance.now();

    // Trim every page, then show the whole pages again.
    await crop.start(0);
    await wait(400);
    crop.scope = "all";
    await tick();
    button("Trim White Margins").click();
    await settle();
    step(`trimmed all ${session.doc!.pageCount} pages in ${((performance.now() - t0) / 1000).toFixed(1)}s: ${sizes()}; "${editor.notice}"`);
    await crop.start(0);
    await wait(400);
    crop.scope = "all";
    await tick();
    button("Show Whole Page").click();
    await settle();
    step(`whole pages: ${sizes()}`);
    if (sizes() !== original) throw new Error("Show Whole Page should restore every page");

    for (let i = 0; i < 4; i++) {
      editor.undo();
      await settle();
    }
    step(`undone four times: ${sizes()}; can undo ${editor.docState?.canUndo}`);
    await crop.start(0);
    await wait(300);
    document.querySelector<HTMLElement>(".crop .box")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await tick();
    step(`escape: bar ${!!bar()}, box ${!!document.querySelector(".crop")}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runImages(log: Log, dir: string) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const dialog = () => document.querySelector<HTMLElement>('.sheet[role=dialog]');
  const sizes = () => session.doc!.pages.map((p) => `${Math.round(p.width)}×${Math.round(p.height)}`).join(" ");
  const pick = (sel: string, value: string) => {
    const el = dialog()!.querySelector<HTMLSelectElement>(sel)!;
    el.value = value;
    el.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const button = (text: string) => [...dialog()!.querySelectorAll<HTMLButtonElement>("button")].find((b) => b.textContent?.trim() === text);
  // Opens the dialog the way the palette does after the file picker.
  const show = async (mode: "new" | "insert", files: string[]) => {
    window.dispatchEvent(new CustomEvent("feuillet-smoke-images", { detail: { mode, files } }));
    await wait(500);
    if (!dialog()) throw new Error("no images dialog");
  };
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(600);
    const files = ["wide.png", "tall.heic", "wide.jpg"].map((f) => `${dir}/${f}`);
    await show("new", files);
    pick("#img-size", "a4");
    await tick();
    pick("#img-margin", "36");
    // Move the JPEG up one place: png, jpg, heic.
    dialog()!.querySelector<HTMLButtonElement>('button[aria-label="Move wide.jpg up"]')!.click();
    await tick();
    const order = [...dialog()!.querySelectorAll(".files .name")].map((n) => n.textContent).join(", ");
    step(`dialog: ${order}`);
    const tabs = session.tabs.length;
    button("Create PDF")!.click();
    for (let i = 0; i < 100 && session.tabs.length === tabs; i++) await wait(100);
    await wait(800);
    step(`new tab: ${session.tabs.length - tabs} more, "${session.doc?.fileName ?? "untitled"}", dirty ${session.dirty}, ${session.doc!.pageCount} pages: ${sizes()}; "${editor.notice}"`);
    if (sizes() !== "842×595 842×595 595×842") throw new Error("expected two landscape A4 pages and a portrait one");

    // Back to the PDF: insert the PNG and the HEIC after page 1 at their own size.
    await session.activate(session.tabs[0]!.doc.id);
    await wait(800);
    const before = session.doc!.pageCount;
    await show("insert", [files[0]!, files[1]!]);
    pick("#img-size", "image");
    await tick();
    const after = dialog()!.querySelector<HTMLInputElement>("#img-after")!;
    after.value = "1";
    after.dispatchEvent(new Event("input", { bubbles: true }));
    await tick();
    button("Insert")!.click();
    await wait(1500);
    await editor.settle();
    step(`inserted: ${before} → ${session.doc!.pageCount} pages; pages 1-4 ${sizes().split(" ").slice(0, 4).join(" ")}; "${editor.notice}"`);
    editor.undo();
    await editor.settle();
    await wait(500);
    step(`undone: ${session.doc!.pageCount} pages`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runBates(log: Log, dir: string) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(800);
    await palette("headers footers");
    const dialog = document.querySelector<HTMLElement>('[aria-label="Headers, footers and watermark"]')!;
    const button = (label: string) => [...dialog.querySelectorAll("button")].find((b) => b.textContent?.trim() === label);
    const field = (label: string) =>
      [...dialog.querySelectorAll<HTMLLabelElement>(".bates label")].find((l) => l.textContent?.trim().startsWith(label))!.querySelector("input")!;
    const set = (input: HTMLInputElement, value: string) => {
      input.value = value;
      input.dispatchEvent(new Event("input", { bubbles: true }));
    };
    button("Bates number")!.click();
    set(field("Prefix"), "ACME-");
    set(field("Digits"), "5");
    set(field("Start at"), "990");
    await tick();
    step(`sample: ${dialog.querySelector(".bates .hint")?.textContent?.trim()}`);
    button("Apply")!.click();
    await wait(300);
    await editor.settle();
    const text = async (p: number) => (await viewerApi.pageText(viewer.doc!.id, p)).runs.map((r) => r.text).join(" ");
    const n = viewer.doc.pageCount;
    step(`open file: page 1 ${(await text(0)).includes("ACME-00990")}, page ${n} ${(await text(n - 1)).includes(`ACME-${String(989 + n).padStart(5, "0")}`)}; ${editor.notice}`);

    // Several files: the same settings, counter running on.
    await palette("headers footers");
    const again = document.querySelector<HTMLElement>('[aria-label="Headers, footers and watermark"]')!;
    const start = again.querySelector<HTMLElement>(".bates .hint")?.textContent?.trim();
    window.dispatchEvent(
      new CustomEvent("feuillet-smoke-bates", { detail: { inputs: ["a", "b", "c"].map((f) => `${dir}/${f}.pdf`), folder: `${dir}/out` } }),
    );
    for (let i = 0; i < 100 && !again.querySelector(".results"); i++) await wait(100);
    const rows = [...again.querySelectorAll(".results li")].map((li) => li.textContent?.replace(/\s+/g, " ").trim());
    step(`reopened: ${start}; files: ${rows.join(" | ")}; error: ${again.querySelector(".error")?.textContent ?? "none"}`);
    step(`after: ${[...again.querySelectorAll(".bates .hint")].pop()?.textContent?.trim()}`);
    if (rows.length !== 3) throw new Error("expected three numbered files");
    again.querySelectorAll("button").forEach((b) => b.textContent?.trim() === "Cancel" && b.click());
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}

async function runMeasure(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  try {
    while (!viewer.doc) await wait(100);
    await openedFresh();
    await wait(1000);
    const doc = viewer.doc.id;
    const page = viewer.currentPage;
    await palette("measure");
    await wait(400);
    const bar = () => document.querySelector<HTMLElement>('[role=toolbar][aria-label="Measure"]');
    const layer = () => document.querySelector<HTMLElement>(`.page[data-page="${page + 1}"] .measure`)!;
    if (!bar() || !layer()) throw new Error("no measure bar or layer");
    // Clicks at page points (x, y from the top left of the page as shown).
    const scale = viewer.layout.scale;
    const at = (x: number, y: number, extra: PointerEventInit = {}) => {
      const r = layer().getBoundingClientRect();
      const init = { clientX: r.left + x * scale, clientY: r.top + y * scale, bubbles: true, button: 0, pointerId: 1, ...extra };
      layer().dispatchEvent(new PointerEvent("pointermove", init));
      layer().dispatchEvent(new PointerEvent("pointerdown", init));
    };
    const measures = async () => {
      await editor.settle();
      return (await editApi.listAnnots(doc, page)).annotations.filter((a) => a.kind === "measure");
    };
    const before = (await measures()).length;
    step(`bar: ${bar()!.textContent?.replace(/\s+/g, " ").trim()}`);

    // Distance: 144 pt across = 2 in = 50.8 mm.
    at(100, 100);
    at(244, 100);
    await wait(600);
    let list = await measures();
    step(`distance: ${list.length - before} added, "${list[list.length - 1]?.contents}"`);

    // Area: a 72 × 72 pt square, the fourth corner closing with Enter.
    bar()!.querySelectorAll<HTMLButtonElement>("button[role=radio]")[2]!.click();
    await tick();
    at(100, 200);
    at(172, 200);
    at(172, 272);
    at(100, 272);
    await tick();
    const live = layer().querySelector(".readout")?.textContent;
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await wait(600);
    list = await measures();
    step(`area: live "${live}", saved "${list[list.length - 1]?.contents}"`);

    // Scale: a 72 pt line is 10 ft, then a 144 pt distance is 20 ft.
    [...bar()!.querySelectorAll("button")].find((b) => b.textContent?.includes("Set Scale"))!.click();
    await tick();
    at(100, 400);
    at(172, 400);
    await tick();
    const known = bar()!.querySelector<HTMLInputElement>('input[type=number]')!;
    known.value = "10";
    known.dispatchEvent(new Event("input", { bubbles: true }));
    bar()!.querySelector<HTMLSelectElement>(".calibrate select")!.value = "ft";
    bar()!.querySelector<HTMLSelectElement>(".calibrate select")!.dispatchEvent(new Event("change", { bubbles: true }));
    await tick();
    bar()!.querySelector<HTMLButtonElement>(".calibrate button[type=submit]")!.click();
    await tick();
    step(`scale: ${bar()!.querySelector(".source")?.textContent}; ${editor.notice}`);
    at(100, 450);
    at(244, 450, { shiftKey: true });
    await wait(600);
    list = await measures();
    step(`scaled distance: "${list[list.length - 1]?.contents}", ${list.length - before} measurements`);
    editor.undo();
    await editor.settle();
    step(`after undo: ${(await measures()).length - before}`);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await tick();
    step(`closed: ${!bar()}`);
    step("done");
  } catch (err) {
    step(`FAILED: ${err instanceof Error ? err.stack : String(err)}`);
  }
}
