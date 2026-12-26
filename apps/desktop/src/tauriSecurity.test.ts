import { describe, expect, it } from "vitest";
import indexHtml from "../index.html?raw";
import tauriConfigRaw from "../src-tauri/tauri.conf.json?raw";

const tauriConfig = JSON.parse(tauriConfigRaw) as {
  app: { security: { csp: string; devCsp?: string } };
};

describe("Tauri webview security baseline", () => {
  it("keeps a restrictive production CSP and a loopback-only dev CSP", () => {
    const { csp, devCsp } = tauriConfig.app.security;
    expect(typeof csp).toBe("string");
    expect(csp).toContain("default-src 'self'");
    expect(csp).toContain("script-src 'self'");
    expect(csp).toContain("object-src 'none'");
    expect(csp).toContain("connect-src ipc: http://ipc.localhost");
    expect(csp).not.toContain("'unsafe-eval'");
    expect(csp).not.toContain("script-src 'self' 'unsafe-inline'");
    expect(csp).not.toContain("https://");
    expect(csp).not.toMatch(/http:\/\/(?!(?:ipc|asset)\.localhost)/);
    expect(devCsp).toContain("http://127.0.0.1:1420");
    expect(devCsp).toContain("ws://127.0.0.1:1420");
    expect(devCsp).not.toContain("*");
  });

  it("ships no inline scripts in index.html (only the module entry)", () => {
    const scripts = [...indexHtml.matchAll(/<script\b[^>]*>/g)].map((match) => match[0]);
    expect(scripts).toHaveLength(1);
    expect(scripts[0]).toContain('type="module"');
    expect(scripts[0]).toContain('src="/src/main.tsx"');
    expect(indexHtml).not.toMatch(/<script(?![^>]*\bsrc=)[^>]*>/i);
  });
});
