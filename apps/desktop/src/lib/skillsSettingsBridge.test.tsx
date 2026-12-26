import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { createTauriBridge, TAURI_COMMANDS } from "./bridge";
import {
  MOCK_SKILLS_SETTINGS_DETAIL,
  skillSourceLabelKey,
  type SkillDetailView,
  type SkillsSettingsView,
} from "./skillsSettings";
import {
  SkillsSettingsContent,
  SkillsSettingsPanel,
} from "../components/settings/SkillsSettingsPanel";

const view: SkillsSettingsView = {
  playbooks: {
    dir: "/tmp/config/playbooks",
    exists: true,
    state: "ok",
    skills: [
      {
        id: "local:jianying",
        name: "jianying-rebuild",
        description: "Rebuild a draft",
        source: "local",
        triggers: ["剪映", "draft"],
        overridden: false,
        chars: 42,
        file: "jianying.md",
      },
      {
        id: "synced:jianying",
        name: "jianying-rebuild",
        description: "Synced copy",
        source: "synced",
        triggers: ["剪映"],
        overridden: true,
        chars: 10,
        file: "synced/jianying.md",
      },
    ],
    errors: [{ file: "no-front.md", code: "missing_frontmatter", error: "skill file must start with ---" }],
    error: null,
  },
  plugins: {
    dir: "/tmp/config/plugins",
    exists: true,
    state: "ok",
    plugins: [
      {
        dirName: "good",
        valid: true,
        id: "good",
        name: "Good Plugin",
        version: "1.2.3",
        license: "MIT",
        source: "original",
        catalogVersion: 1,
        actions: [{ id: "good.run", summary: "Run it", mutating: true }],
        permissions: { apps: ["Finder"], needsForeground: true, writesFiles: false, network: false },
        error: null,
        errorCode: null,
      },
      {
        dirName: "bad",
        valid: false,
        id: null,
        name: null,
        version: null,
        license: null,
        source: null,
        catalogVersion: null,
        actions: [],
        permissions: null,
        error: "manifest parse failed",
        errorCode: "plugin_parse_error",
      },
    ],
    error: null,
  },
  catalog: { version: 2, coreEntries: 12, pluginActions: 1 },
  note: "Read-only local discovery note.",
};

const detail: SkillDetailView = {
  id: "local:jianying",
  name: "jianying-rebuild",
  description: "Rebuild a draft",
  source: "local",
  triggers: ["剪映", "draft"],
  file: "jianying.md",
  chars: 42,
  truncated: false,
  body: "# Steps\nDo this.",
};

describe("skills settings bridge", () => {
  it("maps skills_settings_get/read and preserves structured errors", async () => {
    const calls: { command: string; args?: Record<string, unknown> }[] = [];
    const bridge = createTauriBridge(async <T,>(command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      return (command === "skills_settings_read" ? detail : view) as T;
    });
    expect((await bridge.getSkillsSettings()).data).toEqual(view);
    expect((await bridge.readSkill("local:jianying")).data).toEqual(detail);
    expect(calls).toEqual([
      { command: "skills_settings_get", args: undefined },
      { command: "skills_settings_read", args: { id: "local:jianying" } },
    ]);
    expect(TAURI_COMMANDS).toContain("skills_settings_get");
    expect(TAURI_COMMANDS).toContain("skills_settings_read");

    const failing = createTauriBridge(async () => {
      throw { status: 404, code: "skill_not_found", message: "missing" };
    });
    const failed = await failing.readSkill("local:missing");
    expect(failed.errorCode).toBe("skill_not_found");
    expect(failed.errorStatus).toBe(404);
    expect(failed.data).toBeNull();
    const listFailed = await failing.getSkillsSettings();
    expect(listFailed.data.playbooks.state).toBe("skill_not_found");
    expect(listFailed.data.playbooks.skills).toEqual([]);
  });

  it("renders skills, overridden marker, invalid entries, plugins and detail", () => {
    const html = renderToStaticMarkup(
      <SkillsSettingsContent
        view={view}
        source="tauri"
        loading={false}
        error={null}
        detail={detail}
        detailLoadingId={null}
        detailError={null}
        onRefresh={() => {}}
        onRead={() => {}}
      />,
    );
    expect(html).toContain("Skills &amp; playbooks");
    expect(html).toContain("data-testid=\"skill-row-local:jianying\"");
    expect(html).toContain("data-overridden=\"true\"");
    expect(html).toContain("overridden by local");
    expect(html).toContain("missing_frontmatter");
    expect(html).toContain("data-testid=\"plugin-row-good\"");
    expect(html).toContain("plugin_parse_error");
    expect(html).toContain("data-testid=\"skill-detail\"");
    expect(html).toContain("# Steps");
    expect(html).toContain("catalog v2 · 12 core entries · 1 plugin actions");
    expect(skillSourceLabelKey("synced")).toBe("skills.source.synced");
  });

  it("renders an explicit mock panel without claiming skill or plugin state", () => {
    const html = renderToStaticMarkup(<SkillsSettingsPanel />);
    expect(html).toContain(MOCK_SKILLS_SETTINGS_DETAIL);
    expect(html).not.toContain("data-testid=\"skill-row-local:jianying\"");
  });
});
