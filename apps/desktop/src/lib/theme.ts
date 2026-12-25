// Theme mode resolution, system appearance detection and DOM application.
// Persisted through DesktopSettings (localStorage); components read settings.theme.

export type ThemeMode = "system" | "dark" | "light";
export type ResolvedTheme = "dark" | "light";

export const THEME_MODES: readonly ThemeMode[] = ["system", "dark", "light"];
export const DEFAULT_THEME_MODE: ThemeMode = "system";

export interface ThemeEnvironment {
  /** When provided, overrides window.matchMedia detection (tests). */
  prefersDark?: boolean | null;
}

export function isThemeMode(value: unknown): value is ThemeMode {
  return value === "system" || value === "dark" || value === "light";
}

/** Reads `prefers-color-scheme: dark`; null when no matchMedia is available. */
export function systemPrefersDark(): boolean | null {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return null;
  try {
    return window.matchMedia("(prefers-color-scheme: dark)").matches;
  } catch {
    return null;
  }
}

/** Resolve a theme mode to dark/light. System mode follows matchMedia, dark fallback. */
export function resolveTheme(mode: ThemeMode, env: ThemeEnvironment = {}): ResolvedTheme {
  if (mode === "dark" || mode === "light") return mode;
  const prefersDark = env.prefersDark === undefined ? systemPrefersDark() : env.prefersDark;
  if (prefersDark === null || prefersDark === undefined) return "dark";
  return prefersDark ? "dark" : "light";
}

/** Apply resolved theme to <html data-theme> and color-scheme. Safe without a DOM. */
export function applyTheme(theme: ResolvedTheme, root?: HTMLElement | null): void {
  const target =
    root ?? (typeof document !== "undefined" ? document.documentElement : null);
  if (!target) return;
  target.dataset.theme = theme;
  target.style.colorScheme = theme;
}

/** Subscribe to system appearance changes; returns an unsubscribe function. */
export function watchSystemTheme(onChange: (prefersDark: boolean) => void): () => void {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return () => {};
  let query: MediaQueryList;
  try {
    query = window.matchMedia("(prefers-color-scheme: dark)");
  } catch {
    return () => {};
  }
  const listener = (event: MediaQueryListEvent) => onChange(event.matches);
  if (typeof query.addEventListener === "function") {
    query.addEventListener("change", listener);
    return () => query.removeEventListener("change", listener);
  }
  // Safari < 14 fallback.
  const legacy = query as MediaQueryList & {
    addListener?: (fn: (event: MediaQueryListEvent) => void) => void;
    removeListener?: (fn: (event: MediaQueryListEvent) => void) => void;
  };
  legacy.addListener?.(listener);
  return () => legacy.removeListener?.(listener);
}
