import { describe, expect, it } from "vitest";
import {
  LOCALE_HTML_LANG,
  LOCALE_LABELS,
  LOCALES,
  applyDocumentLocale,
  detectLocale,
  en,
  isLocale,
  messageKeys,
  placeholderNames,
  resolveLocale,
  resolveMessage,
  t,
  zhHans,
  zhHant,
} from "./i18n";

describe("i18n dictionaries", () => {
  it("has every key in en, zhHans and zhHant, non-empty and with matching placeholders", () => {
    const keys = messageKeys();
    expect(keys.length).toBeGreaterThan(100);
    for (const key of keys) {
      for (const dict of [en, zhHans, zhHant]) {
        const value = dict[key];
        expect(typeof value, `${key} should be a string`).toBe("string");
        expect(value.trim().length, `${key} should be non-empty`).toBeGreaterThan(0);
        expect(placeholderNames(value), `${key} placeholders`).toEqual(placeholderNames(en[key]));
      }
    }
  });

  it("translates primary surfaces in both Chinese dictionaries", () => {
    for (const key of [
      "app.skipMain",
      "nav.workspace",
      "screen.home.label",
      "screen.settings.label",
      "home.readinessTitle",
      "settings.section.general",
      "settings.general.language",
      "settings.general.theme",
      "onboarding.step.consent",
      "consent.record",
      "session.run",
      "approval.allow",
      "voice.start",
      "history.copy",
      "tasks.boardTitle",
      "output.title",
      "about.title",
      "point.place",
      "permissions.requiredTcc",
      "helper.start",
      "byok.save",
    ] as const) {
      expect(zhHans[key], `zhHans ${key}`).not.toBe(en[key]);
      expect(zhHant[key], `zhHant ${key}`).not.toBe(en[key]);
    }
  });
});

describe("locale detection and resolution", () => {
  it("maps system language tags to supported locales", () => {
    expect(detectLocale("zh-TW")).toBe("zhHant");
    expect(detectLocale("zh-HK")).toBe("zhHant");
    expect(detectLocale("zh-Hant")).toBe("zhHant");
    expect(detectLocale("zh-Hant-TW")).toBe("zhHant");
    expect(detectLocale("zh_CN")).toBe("zhHans");
    expect(detectLocale("zh-Hans-CN")).toBe("zhHans");
    expect(detectLocale("zh")).toBe("zhHans");
    expect(detectLocale("en-US")).toBe("en");
    expect(detectLocale("fr-FR")).toBe("en");
    expect(detectLocale(undefined)).toBe("en");
    expect(detectLocale("")).toBe("en");
  });

  it("follows system locale unless an explicit preference is persisted", () => {
    expect(resolveLocale(null, "zhHant")).toBe("zhHant");
    expect(resolveLocale(undefined, "zhHans")).toBe("zhHans");
    expect(resolveLocale("en", "zhHant")).toBe("en");
    expect(resolveLocale("zhHant", "en")).toBe("zhHant");
    expect(isLocale("zhHans")).toBe(true);
    expect(isLocale("zh-Hans")).toBe(false);
    expect(LOCALES).toEqual(["en", "zhHans", "zhHant"]);
    expect(LOCALE_LABELS.zhHans).toBe("简体中文");
    expect(LOCALE_LABELS.zhHant).toBe("繁體中文");
  });

  it("applies documentElement.lang from the locale", () => {
    const root = { lang: "" } as unknown as HTMLElement;
    applyDocumentLocale("zhHans", root);
    expect(root.lang).toBe("zh-Hans");
    applyDocumentLocale("zhHant", root);
    expect(root.lang).toBe("zh-Hant");
    applyDocumentLocale("en", root);
    expect(root.lang).toBe("en");
    expect(LOCALE_HTML_LANG).toEqual({ en: "en", zhHans: "zh-Hans", zhHant: "zh-Hant" });
  });
});

describe("t() interpolation and fallback", () => {
  it("interpolates named parameters", () => {
    expect(t("en", "app.versionLine", { version: "1.0.0", seen: 2, total: 7 })).toBe("v1.0.0 · 2/7 onboarding");
    expect(t("zhHans", "onboarding.stepOf", { index: 1, total: 7 })).toContain("1");
    expect(t("zhHant", "app.versionLine", { version: "1.0.0", seen: 2, total: 7 })).toContain("1.0.0");
  });

  it("falls back to English for missing/empty values and then to the key", () => {
    expect(resolveMessage({}, "app.skipMain")).toBe(en["app.skipMain"]);
    expect(resolveMessage({ ...zhHans, "app.skipMain": "" }, "app.skipMain")).toBe(en["app.skipMain"]);
    expect(resolveMessage({ ...zhHans, "app.skipMain": "   " }, "app.skipMain")).toBe(en["app.skipMain"]);
    expect(resolveMessage({ ...zhHans }, "settings.title")).toBe(zhHans["settings.title"]);
    expect(resolveMessage({}, "not.a.real.key" as never)).toBe("not.a.real.key");
    expect(t("en", "not.a.real.key" as never)).toBe("not.a.real.key");
    expect(placeholderNames("a {one} b {two}")).toEqual(["one", "two"]);
  });
});
