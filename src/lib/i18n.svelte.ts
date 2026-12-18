// The interface's language. Strings are written in English and passed
// through t(), which looks them up in the chosen language's dictionary and
// fills in {placeholders}; a string without a translation shows in English.
import { fr } from "./locales/fr";

export type Locale = "en" | "fr";
export const LOCALES: { id: Locale; name: string }[] = [
  { id: "en", name: "English" },
  { id: "fr", name: "Français" },
];

const KEY = "feuillet.locale";
const DICTIONARIES: Record<Locale, Record<string, string>> = { en: {}, fr };

class I18n {
  locale = $state<Locale>("en");

  /** The saved choice, else the system's language when there is a translation. */
  start() {
    const saved = localStorage.getItem(KEY);
    const system = navigator.language.toLowerCase().startsWith("fr") ? "fr" : "en";
    this.use(saved === "en" || saved === "fr" ? saved : system);
  }

  /** Switches language; `remember` keeps it for the next launch. */
  use(locale: Locale, remember = false) {
    this.locale = locale;
    document.documentElement.lang = locale;
    if (remember) localStorage.setItem(KEY, locale);
  }
}

export const i18n = new I18n();

type Params = Record<string, string | number>;

/** `text`, in the interface's language, with `{name}` filled from `params`.
 * A word with two meanings takes a context before a bar ("noun|Reply"),
 * which keeps its translations apart and is dropped in English. */
export function t(text: string, params?: Params): string {
  const out = DICTIONARIES[i18n.locale][text] ?? text.slice(text.indexOf("|") + 1);
  return params ? fill(out, params) : out;
}

/** The singular or plural form for `n` (French treats 0 as singular); `{n}`
 * is filled with the number. */
export function tn(n: number, one: string, other: string, params?: Params): string {
  const singular = i18n.locale === "fr" ? Math.abs(n) < 2 : n === 1;
  return t(singular ? one : other, { n: n.toLocaleString(i18n.locale), ...params });
}

function fill(text: string, params: Params): string {
  return text.replace(/\{(\w+)\}/g, (all, name: string) => (name in params ? String(params[name]) : all));
}
