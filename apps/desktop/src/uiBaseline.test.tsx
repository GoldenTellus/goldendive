import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { App } from "./App";
import { HomeScreen } from "./screens/HomeScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { I18nProvider } from "./hooks/useI18n";
import { defaultOnboarding } from "./lib/onboarding";
import { defaultSettings } from "./lib/settings";
import { createMockBackendData } from "./lib/bridge";
import type { BackendSnapshot } from "./hooks/useBackend";

function mockSnapshot(): BackendSnapshot {
  const mock = createMockBackendData();
  return {
    loading: false,
    source: "mock",
    error: null,
    status: mock.status,
    version: mock.version,
    helper: mock.helper,
    relay: mock.relay,
    permissions: mock.permissions,
    specs: mock.specs,
    panels: mock.panels,
    panelError: null,
    refreshingPermissions: false,
    refreshPermissions: async () => {},
    refreshAll: async () => {},
    openPanel: async () => {},
    closePanel: async () => {},
    hidePanels: async () => {},
    setPanelClickThrough: async () => {},
  };
}

const noop = () => {};

function settingsHtml(locale: "en" | "zhHans" | "zhHant", settings = defaultSettings()): string {
  return renderToStaticMarkup(
    <I18nProvider locale={locale}>
      <SettingsScreen
        settings={settings}
        onChange={noop}
        onboarding={defaultOnboarding()}
        backend={mockSnapshot()}
        onNavigate={noop}
      />
    </I18nProvider>,
  );
}

describe("i18n provider across primary surfaces", () => {
  it("renders the shell in English by default with a skip link and main landmark", () => {
    const html = renderToStaticMarkup(<App />);
    expect(html).toContain('class="gd-skip-link" href="#gd-main"');
    expect(html).toContain("Skip to main content");
    expect(html).toContain('id="gd-main"');
    expect(html).toContain('aria-label="Primary navigation"');
    expect(html).toContain("Home / HUD");
  });

  it("renders primary Home content in Simplified Chinese", () => {
    const html = renderToStaticMarkup(
      <I18nProvider locale="zhHans">
        <HomeScreen
          backend={mockSnapshot()}
          onboarding={defaultOnboarding()}
          settings={defaultSettings()}
          onUpdateSettings={noop}
          onNavigate={noop}
          resumeNotice={false}
        />
      </I18nProvider>,
    );
    expect(html).toContain("会话就绪状态");
    expect(html).toContain("确认");
    expect(html).not.toContain("Session readiness");
  });

  it("renders Settings with language and appearance selectors in Traditional Chinese", () => {
    const html = settingsHtml("zhHant");
    expect(html).toContain("設定");
    expect(html).toContain("一般");
    expect(html).toContain("語言");
    expect(html).toContain("主題");
    expect(html).toContain("系統");
    expect(html).toContain("深色");
    expect(html).toContain("淺色");
    expect(html).toContain("English");
    expect(html).toContain("简体中文");
    expect(html).toContain("繁體中文");
    expect(html).not.toContain("Settings</div>");
  });

  it("renders English language/theme controls with accessible labels", () => {
    const html = settingsHtml("en");
    expect(html).toContain('aria-label="Language"');
    expect(html).toContain('aria-label="Theme"');
    expect(html).toContain("English");
    expect(html).toContain("简体中文");
    expect(html).toContain("繁體中文");
    expect(html).toContain("System");
    expect(html).toContain("Dark");
    expect(html).toContain("Light");
    expect(html).toContain('role="radiogroup"');
    expect(html).toContain('role="radio"');
  });
});

describe("theme and accessibility CSS baseline", () => {
  const themeCss = readFileSync(new URL("./styles/theme.css", import.meta.url), "utf8");
  const baseCss = readFileSync(new URL("./styles/base.css", import.meta.url), "utf8");

  it("defines light theme tokens, color-scheme and overrides", () => {
    expect(themeCss).toContain('[data-theme="light"]');
    expect(themeCss).toContain("color-scheme: light");
    expect(themeCss).toContain("color-scheme: dark");
    expect(themeCss).toContain("--gd-text:");
    expect(themeCss).toContain("--gd-muted:");
    expect(themeCss).toContain(".gd-preview-card");
    expect(themeCss).toContain(".gd-panel-window");
    expect(baseCss).toContain("--gd-focus:");
  });

  it("includes focus-visible, skip link and prefers-reduced-motion rules", () => {
    expect(baseCss).toContain(":focus-visible");
    expect(themeCss).toContain(":focus-visible");
    expect(themeCss).toContain(".gd-skip-link");
    expect(themeCss).toContain("@media (prefers-reduced-motion: reduce)");
    expect(themeCss).toContain("transition-duration: 0.01ms !important");
    expect(themeCss).toContain("animation-duration: 0.01ms !important");
  });

  it("keeps light-theme text tokens above 4.5:1 contrast", () => {
    const ratio = (fg: string, bg: string): number => {
      const lum = (hex: string): number => {
        const [r, g, b] = [1, 3, 5].map((offset) => parseInt(hex.slice(offset, offset + 2), 16) / 255);
        const channel = (value: number) => (value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
        return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
      };
      const [l1, l2] = [lum(fg), lum(bg)].sort((a, b) => b - a);
      return (l1 + 0.05) / (l2 + 0.05);
    };
    expect(ratio("#141a24", "#f6f8fc")).toBeGreaterThanOrEqual(4.5);
    expect(ratio("#485364", "#f6f8fc")).toBeGreaterThanOrEqual(4.5);
    expect(ratio("#b42318", "#ffffff")).toBeGreaterThanOrEqual(4.5);
    expect(ratio("#7a4200", "#ffffff")).toBeGreaterThanOrEqual(4.5);
    expect(ratio("#0b4f9e", "#ffffff")).toBeGreaterThanOrEqual(4.5);
    expect(ratio("#17663a", "#ffffff")).toBeGreaterThanOrEqual(4.5);
  });
});
