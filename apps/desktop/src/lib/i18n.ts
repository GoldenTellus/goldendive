// Desktop shell i18n: typed message keys, dictionaries, fallback, system detection.
// Persistence lives in DesktopSettings.locale (serialized to localStorage).

import { en, type MessageKey } from "./i18nEn";
import { zhHans } from "./i18nZhHans";
import { zhHant } from "./i18nZhHant";

export { en, zhHans, zhHant };
export type { MessageKey };

export type Locale = "en" | "zhHans" | "zhHant";
export type MessageParams = Record<string, string | number>;

export const LOCALES: readonly Locale[] = ["en", "zhHans", "zhHant"];
export const LOCALE_LABELS: Record<Locale, string> = {
  en: "English",
  zhHans: "简体中文",
  zhHant: "繁體中文",
};
export const LOCALE_HTML_LANG: Record<Locale, string> = {
  en: "en",
  zhHans: "zh-Hans",
  zhHant: "zh-Hant",
};
export const DEFAULT_LOCALE: Locale = "en";

const DICTIONARIES: Record<Locale, Record<MessageKey, string>> = { en, zhHans, zhHant };

export function isLocale(value: unknown): value is Locale {
  return value === "en" || value === "zhHans" || value === "zhHant";
}

/**
 * Map a BCP-47 language tag to a supported locale.
 * zh-TW / zh-HK / zh-MO / zh-Hant* -> zhHant; other zh* -> zhHans; else en.
 */
export function detectLocale(language?: string | null): Locale {
  if (!language) return "en";
  const tag = language.trim().toLowerCase().replace(/_/g, "-");
  if (!tag) return "en";
  if (
    tag === "zh-hant" ||
    tag.startsWith("zh-hant-") ||
    tag === "zh-tw" ||
    tag.startsWith("zh-tw-") ||
    tag === "zh-hk" ||
    tag.startsWith("zh-hk-") ||
    tag === "zh-mo" ||
    tag.startsWith("zh-mo-")
  ) {
    return "zhHant";
  }
  if (tag === "zh" || tag.startsWith("zh-")) return "zhHans";
  return "en";
}

/** System locale from navigator.language; undefined navigator defaults to English. */
export function getSystemLocale(): Locale {
  if (typeof navigator === "undefined") return "en";
  const nav = navigator as Navigator & { languages?: readonly string[] };
  const language = nav.language ?? nav.languages?.[0];
  return detectLocale(language);
}

/** Explicit preference wins; otherwise follow the system language. */
export function resolveLocale(
  preference: Locale | null | undefined,
  systemLocale: Locale = getSystemLocale(),
): Locale {
  return isLocale(preference) ? preference : systemLocale;
}

function interpolate(template: string, params?: MessageParams): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) => {
    const value = params[name];
    return value === undefined || value === null ? match : String(value);
  });
}

/** Resolve a message template from a dictionary with English fallback, then the key itself. */
export function resolveMessage(dict: Partial<Record<MessageKey, string>>, key: MessageKey): string {
  const localized = dict[key];
  const fallback = en[key];
  if (typeof localized === "string" && localized.trim().length > 0) return localized;
  if (typeof fallback === "string" && fallback.trim().length > 0) return fallback;
  return key;
}

/** Look up a message key. Missing or empty values fall back to English, then the key. */
export function t(locale: Locale, key: MessageKey, params?: MessageParams): string {
  const dict = DICTIONARIES[locale] ?? en;
  return interpolate(resolveMessage(dict, key), params);
}

export function messageKeys(): MessageKey[] {
  return Object.keys(en) as MessageKey[];
}

/** Update <html lang> to match the active locale. Safe without a DOM. */
export function applyDocumentLocale(locale: Locale, root?: HTMLElement | null): void {
  const target = root ?? (typeof document !== "undefined" ? document.documentElement : null);
  if (!target) return;
  target.lang = LOCALE_HTML_LANG[locale];
}

/** Extract `{param}` placeholder names from a message template. */
export function placeholderNames(template: string): string[] {
  return [...new Set([...template.matchAll(/\{(\w+)\}/g)].map((match) => match[1]))].sort();
}
