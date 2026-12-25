import { describe, expect, it } from "vitest";
import { App } from "./App";
import { defaultSettings } from "./lib/settings";
import { MOCK_SESSION_DETAIL } from "./lib/session";
import { TaskBoardScreen } from "./screens/TaskBoardScreen";
import { HistoryScreen } from "./screens/HistoryScreen";
import { historyEntry, liveStatus, panel, render, task } from "./test/sessionUiFixtures";

describe("Task board / Output / History real session data", () => {
  it("uses live session tasks and results when Tauri session data is present", () => {
    const session = panel({
      status: liveStatus({ state: "ready" }),
      currentTask: task({ taskId: "task-live", summary: "dry-run · 2 step(s): click, type_text" }),
      history: [historyEntry({ taskId: "task-live" })],
    });
    const html = render(
      <TaskBoardScreen settings={defaultSettings()} onUpdateSettings={() => {}} session={session} />,
    );
    expect(html).toContain("task-live");
    expect(html).toContain("dry-run · 2 step(s): click, type_text");
    expect(html).toContain("live session");
    expect(html).toContain("Latest real session result");
    expect(html).not.toContain("Summarize invoice in Safari");
    expect(html).not.toContain("+1 more (4-row cap)");
    expect(html).not.toContain("hover pauses");
    expect(html).not.toContain(MOCK_SESSION_DETAIL);
  });

  it("keeps preview demo data only when the session bridge is mock", () => {
    const html = render(<TaskBoardScreen settings={defaultSettings()} onUpdateSettings={() => {}} />);
    expect(html).toContain("Summarize invoice in Safari");
    expect(html).toContain("+1 more (4-row cap)");
    expect(html).toContain("Web preview demo only");
  });

  it("renders real session history and falls back to demo history only in preview", () => {
    const session = panel({
      status: liveStatus(),
      history: [
        historyEntry({
          taskId: "task-live",
          status: "error",
          summary: "background · awaiting approval (type_text)",
          errorCode: "confirmation_denied",
          errorMessage: "approval denied by user",
        }),
      ],
    });
    const html = render(<HistoryScreen session={session} />);
    expect(html).toContain("Local in-memory session history");
    expect(html).toContain("task-live");
    expect(html).toContain("confirmation_denied");
    expect(html).toContain("approval denied by user");
    expect(html).toContain("Raw instructions and typed text are never stored");
    expect(html).not.toContain("Summarize invoice in Safari");
    expect(html).not.toContain("approved only");

    const demo = render(<HistoryScreen />);
    expect(demo).toContain("Summarize invoice in Safari");
    expect(demo).toContain("approved only");
  });

  it("shows Session / Run in the app shell with explicit mock preview outside Tauri", () => {
    const html = render(<App />);
    expect(html).toContain("Session / Run");
    expect(html).toContain("mock preview");
    expect(html).toContain(MOCK_SESSION_DETAIL);
  });
});
