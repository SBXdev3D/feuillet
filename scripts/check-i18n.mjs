#!/usr/bin/env node
// Checks the translations in src/lib/locales/*.json against the strings the
// interface uses: every language must translate every string, keep the
// same {placeholders} as the English, and give plural forms its language
// has. Strings passed to t() and tn() as literals are found in the source;
// the French dictionary, which the French smoke run checks against the
// whole window, adds those passed through variables (labels in tables).
//
// Usage: node scripts/check-i18n.mjs [--quiet]
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const localeDir = join(root, "src/lib/locales");
const quiet = process.argv.includes("--quiet");

function files(dir) {
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) return name === "locales" ? [] : files(p);
    return /\.(ts|svelte)$/.test(name) && name !== "smoke.ts" ? [p] : [];
  });
}

const lit = String.raw`"((?:[^"\\]|\\.)*)"`;
const unescape = (s) => JSON.parse(`"${s}"`);
const used = new Set();
for (const f of files(join(root, "src"))) {
  const src = readFileSync(f, "utf8");
  for (const m of src.matchAll(new RegExp(String.raw`\bt\(\s*` + lit, "g"))) used.add(unescape(m[1]));
  for (const m of src.matchAll(new RegExp(String.raw`\btn\(\s*[^,]+,\s*` + lit + String.raw`\s*,\s*` + lit, "g"))) {
    used.add(unescape(m[1]));
    used.add(unescape(m[2]));
  }
}

const locales = readdirSync(localeDir).filter((f) => f.endsWith(".json")).map((f) => f.slice(0, -5));
const load = (code) => JSON.parse(readFileSync(join(localeDir, `${code}.json`), "utf8"));
const catalog = new Set([...used, ...Object.keys(locales.includes("fr") ? load("fr") : {})]);
const holes = (s) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(",");
const english = (k) => k.slice(k.indexOf("|") + 1);

let problems = 0;
const report = (code, msg) => {
  problems++;
  if (!quiet || problems <= 40) console.log(`${code}: ${msg}`);
};
for (const code of locales) {
  const dict = load(code);
  const categories = new Set(new Intl.PluralRules(code).resolvedOptions().pluralCategories);
  for (const key of catalog) if (!(key in dict)) report(code, `missing "${key}"`);
  for (const [key, value] of Object.entries(dict)) {
    if (!catalog.has(key)) report(code, `not used by the interface: "${key}"`);
    const want = holes(english(key));
    const forms = typeof value === "string" ? { other: value } : value;
    if (typeof value !== "string") {
      if (!value || typeof value !== "object" || typeof value.other !== "string") {
        report(code, `"${key}" needs a string, or plural forms with "other"`);
        continue;
      }
      for (const form of Object.keys(value)) if (!categories.has(form)) report(code, `"${key}": ${code} has no "${form}" form`);
    }
    for (const [form, text] of Object.entries(forms)) {
      if (typeof text !== "string" || !text.trim()) report(code, `"${key}" (${form}) is empty`);
      // A form for one item may leave out {n} ("un caractère").
      else if (holes(text) !== want && !(form !== "other" && holes(text) === want.replace(/(^|,)n(,|$)/, "$1").replace(/^,|,$/, "")))
        report(code, `"${key}" (${form}) has {${holes(text)}} instead of {${want}}`);
    }
  }
}
const summary = `${catalog.size} strings, ${locales.length} languages (${locales.join(", ")}), ${problems} problems`;
if (problems) {
  console.log(summary);
  process.exit(1);
}
if (!quiet) console.log(summary);
