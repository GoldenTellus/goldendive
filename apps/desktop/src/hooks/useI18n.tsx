import { createContext, useContext, useMemo, type ReactNode } from "react";
import { t as translate, type Locale, type MessageKey, type MessageParams } from "../lib/i18n";

export interface I18nValue {
  locale: Locale;
  t: (key: MessageKey, params?: MessageParams) => string;
}

// Default context is English so components rendered standalone (tests/SSR) keep English copy.
const I18nContext = createContext<I18nValue>({
  locale: "en",
  t: (key, params) => translate("en", key, params),
});

export function I18nProvider({ locale, children }: { locale: Locale; children: ReactNode }) {
  const value = useMemo<I18nValue>(
    () => ({ locale, t: (key, params) => translate(locale, key, params) }),
    [locale],
  );
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nValue {
  return useContext(I18nContext);
}

/** Non-hook translator for a known locale (used by Shell before/around the provider). */
export function translateFor(locale: Locale): I18nValue["t"] {
  return (key, params) => translate(locale, key, params);
}
