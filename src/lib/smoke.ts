// Scripted walk-throughs for manual QA without input automation. Run only when
// the debug backend reports FEUILLET_SMOKE (see smoke_mode):
//   FEUILLET_SMOKE=viewer        search, selection, tiles, page jumps
//   FEUILLET_SMOKE=edit:<path>   every annotation tool, undo/redo, Save As to <path>
// Each step logs a line; screenshots are taken from outside on a timer.

import { tick } from "svelte";
import { editApi } from "./api";
import { editor } from "./editor.svelte";
import { session } from "./stores.svelte";
import { viewer } from "./viewer.svelte";

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
type Log = (level: string, value: unknown) => void;

export async function runSmoke(mode: string, log: Log) {
  if (mode.startsWith("edit")) return runEdit(mode.slice("edit:".length), log);
  return runViewer(log);
}

async function runViewer(log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  while (!viewer.doc) await wait(100);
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

async function runEdit(savePath: string, log: Log) {
  const step = (msg: string) => log("smoke", `${(performance.now() / 1000).toFixed(1)}s ${msg}`);
  const count = async () => (await editApi.listAnnots(viewer.doc!.id, 0)).annotations.map((a) => a.kind).join(",");
  try {
    while (!viewer.doc) await wait(100);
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

    // 6. The Annotations tab.
    const tab = [...document.querySelectorAll<HTMLButtonElement>('.tabs [role="tab"]')].find((b) => b.textContent?.trim() === "Annotations");
    tab?.click();
    await wait(1500);
    step(`sidebar lists ${document.querySelectorAll(".list li").length} annotations`);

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
