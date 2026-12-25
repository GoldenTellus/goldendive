import { describe, expect, it, vi } from "vitest";
import {
  DEFAULT_THEME_MODE,
  THEME_MODES,
  applyTheme,
  isThemeMode,
  resolveTheme,
  systemPrefersDark,
  watchSystemTheme,
} from "./theme";

describe("theme resolution", () => {
  it("validates mode values", () => {
    expect(THEME_MODES).toEqual(["system", "dark", "light"]);
    expect(DEFAULT_THEME_MODE).toBe("system");
    expect(isThemeMode("system")).toBe(true);
    expect(isThemeMode("light")).toBe(true);
    expect(isThemeMode("solarized")).toBe(false);
    expect(isThemeMode(null)).toBe(false);
  });

  it("resolves system mode from matchMedia and defaults to dark when unknown", () => {
    expect(resolveTheme("system", { prefersDark: true })).toBe("dark");
    expect(resolveTheme("system", { prefersDark: false })).toBe("light");
    expect(resolveTheme("system", { prefersDark: null })).toBe("dark");
    expect(resolveTheme("dark", { prefersDark: false })).toBe("dark");
    expect(resolveTheme("light", { prefersDark: true })).toBe("light");
    // Node has no window.matchMedia: system resolution defaults to dark.
    expect(systemPrefersDark()).toBeNull();
    expect(resolveTheme("system")).toBe("dark");
  });

  it("applies data-theme and color-scheme without requiring a DOM", () => {
    const dataset: Record<string, string> = {};
    const style: Record<string, string> = {};
    const root = { dataset, style } as unknown as HTMLElement;
    applyTheme("light", root);
    expect(dataset.theme).toBe("light");
    expect(style.colorScheme).toBe("light");
    applyTheme("dark", root);
    expect(dataset.theme).toBe("dark");
    expect(style.colorScheme).toBe("dark");
    expect(() => applyTheme("light")).not.toThrow();
  });

  it("watches system appearance changes", () => {
    const listeners: Array<(event: { matches: boolean }) => void> = [];
    const remove = vi.fn();
    const originalWindow = (globalThis as { window?: unknown }).window;
    (globalThis as { window?: unknown }).window = {
      matchMedia: () => ({
        matches: false,
        addEventListener: (_type: string, fn: (event: { matches: boolean }) => void) => listeners.push(fn),
        removeEventListener: remove,
      }),
    };
    const seen: boolean[] = [];
    const stop = watchSystemTheme((dark) => seen.push(dark));
    listeners[0]?.({ matches: true });
    listeners[0]?.({ matches: false });
    stop();
    expect(seen).toEqual([true, false]);
    expect(remove).toHaveBeenCalledTimes(1);
    (globalThis as { window?: unknown }).window = originalWindow;
  });
});
