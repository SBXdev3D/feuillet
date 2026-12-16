// Scripted walk through the viewer for manual QA without input automation.
// Runs only when the debug backend reports FEUILLET_SMOKE (see smoke_mode).
// Each step logs a line; screenshots are taken from outside on a timer.

import { tick } from "svelte";
import { viewer } from "./viewer.svelte";

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function runSmoke(log: (level: string, value: unknown) => void) {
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
