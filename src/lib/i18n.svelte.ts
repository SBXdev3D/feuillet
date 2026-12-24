// The interface's language. Strings are written in English and passed
// through t(), which looks them up in the chosen language's dictionary
// (src/lib/locales/<code>.json) and fills in {placeholders}; a string
// without a translation shows in English.
//
// A dictionary maps each English string to its translation. A string with
// a count (see tn) may map to an object with a form for each plural
// category the language has ("one", "few", "many", "other"…), as
// Intl.PluralRules names them.

/** A language Feuillet can be shown in. */
export type Locale = string;

export type Entry = string | Partial<Record<Intl.LDMLPluralRule, string>>;
type Dictionary = Record<string, Entry>;

/** Every language, in its own words. Only those with a dictionary are offered. */
const NAMES: Record<string, string> = {
  en: "English",
  fr: "Français",
  de: "Deutsch",
  es: "Español",
  it: "Italiano",
  "pt-BR": "Português (Brasil)",
  "pt-PT": "Português (Portugal)",
  nl: "Nederlands",
  pl: "Polski",
  ru: "Русский",
  uk: "Українська",
  tr: "Türkçe",
  sv: "Svenska",
  da: "Dansk",
  nb: "Norsk bokmål",
  fi: "Suomi",
  cs: "Čeština",
  id: "Bahasa Indonesia",
  vi: "Tiếng Việt",
  "zh-Hans": "简体中文",
  "zh-Hant": "繁體中文",
  ja: "日本語",
  ko: "한국어",
  ar: "العربية",
  he: "עברית",
  fa: "فارسی",
  hi: "हिन्दी",
  th: "ไทย",
};

const loaders = import.meta.glob<{ default: Dictionary }>("./locales/*.json");
const available = Object.keys(loaders).map((p) => p.replace(/^.*\/(.*)\.json$/, "$1"));

export const LOCALES: { id: Locale; name: string }[] = ["en", ...available]
  .filter((id, i, all) => all.indexOf(id) === i)
  .map((id) => ({ id, name: NAMES[id] ?? id }))
  .sort((a, b) => (a.id === "en" ? -1 : b.id === "en" ? 1 : a.name.localeCompare(b.name, "en")));

const KEY = "feuillet.locale";
const offered = new Set(LOCALES.map((l) => l.id));

/** The offered language closest to `tag` (a BCP 47 tag such as "pt-PT" or
 * "zh-TW"), if any. */
export function match(tag: string): Locale | null {
  let loc: Intl.Locale;
  try {
    loc = new Intl.Locale(tag).maximize();
  } catch {
    return null;
  }
  const lang = loc.language;
  const candidates =
    lang === "zh"
      ? [loc.script === "Hant" ? "zh-Hant" : "zh-Hans"]
      : lang === "pt"
        ? [loc.region === "BR" ? "pt-BR" : "pt-PT", "pt-BR"]
        : lang === "no" || lang === "nn"
          ? ["nb"]
          : [`${lang}-${loc.region}`, lang];
  return candidates.find((c) => offered.has(c)) ?? null;
}

class I18n {
  locale = $state<Locale>("en");
  /** The chosen language's strings; empty for English. */
  dictionary = $state.raw<Dictionary>({});
  /** Text runs right to left (Arabic, Hebrew, Persian). */
  rtl = $derived(["ar", "he", "fa"].includes(this.locale));

  /** The saved choice, else the first of the system's languages Feuillet has. */
  async start() {
    const saved = localStorage.getItem(KEY);
    const system = [...navigator.languages, navigator.language].map(match).find((l) => l !== null);
    await this.use(saved && offered.has(saved) ? saved : (system ?? "en"));
  }

  /** Switches language; `remember` keeps it for the next launch. */
  async use(locale: Locale, remember = false) {
    if (!offered.has(locale)) locale = "en";
    const load = loaders[`./locales/${locale}.json`];
    this.dictionary = load ? (await load()).default : {};
    this.locale = locale;
    plural = new Intl.PluralRules(locale);
    document.documentElement.lang = locale;
    document.documentElement.dir = this.rtl ? "rtl" : "ltr";
    if (remember) {
      localStorage.setItem(KEY, locale);
      void import("@tauri-apps/api/core").then(({ invoke }) => invoke("native_language", { code: locale })).catch(() => {});
    }
  }

  /** The name of `locale` in its own language. */
  name(locale: Locale): string {
    return NAMES[locale] ?? locale;
  }
}

export const i18n = new I18n();
let plural = new Intl.PluralRules("en");

type Params = Record<string, string | number>;

/** The English text without its context ("noun|Reply" is "Reply"). */
const plain = (text: string) => text.slice(text.indexOf("|") + 1);

/** `text`, in the interface's language, with `{name}` filled from `params`.
 * A word with two meanings takes a context before a bar ("noun|Reply"),
 * which keeps its translations apart and is dropped in English. */
export function t(text: string, params?: Params): string {
  const entry = i18n.dictionary[text];
  const out = typeof entry === "string" ? entry : (entry?.other ?? plain(text));
  return params ? fill(out, params) : out;
}

/** The form of the sentence for `n`, as the language's plural rules say;
 * `{n}` is filled with the number. `one` and `other` are the English
 * forms, and the dictionary may give either key a string or the other key
 * an object with every form. */
export function tn(n: number, one: string, other: string, params?: Params): string {
  const form = plural.select(n);
  const entry = i18n.dictionary[other];
  let out: string;
  if (entry && typeof entry === "object") {
    out = entry[form] ?? entry.other ?? plain(other);
  } else {
    const key = form === "one" ? one : other;
    const found = i18n.dictionary[key];
    out = typeof found === "string" ? found : plain(key);
  }
  return fill(out, { n: n.toLocaleString(i18n.locale), ...params });
}

/** `value` written for the interface's language ("11.7", "11,7"), with
 * `digits` decimals at most (and exactly, when `fixed`). */
export function num(value: number, digits = 2, fixed = false): string {
  return value.toLocaleString(i18n.locale, { maximumFractionDigits: digits, minimumFractionDigits: fixed ? digits : 0 });
}

/** Whether the language writes decimals with a comma ("2,5"). */
export function decimalComma(): boolean {
  return (1.5).toLocaleString(i18n.locale).includes(",");
}

/** A date and time ("24 déc. 2026, 14:05"), in the interface's language. */
export function dateTime(date: Date | string, time = true): string {
  const d = typeof date === "string" ? new Date(date) : date;
  return d.toLocaleString(i18n.locale, time ? { dateStyle: "medium", timeStyle: "short" } : { dateStyle: "medium" });
}

/** Numbers in `params` are written for the language, strings as they are. */
function fill(text: string, params: Params): string {
  return text.replace(/\{(\w+)\}/g, (all, name: string) => {
    if (!(name in params)) return all;
    const value = params[name]!;
    return typeof value === "number" ? num(value) : value;
  });
}
