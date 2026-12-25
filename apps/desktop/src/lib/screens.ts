export type ScreenId = "home" | "tasks" | "history" | "settings" | "onboarding" | "point" | "about";

export type ScreenGroup = "workspace" | "setup" | "system";

export interface ScreenDef {
  id: ScreenId;
  label: string;
  subtitle: string;
  group: ScreenGroup;
}

export const SCREENS: readonly ScreenDef[] = [
  { id: "home", label: "Home / HUD", subtitle: "Session readiness, HUD state, confirmation and overlay controls", group: "workspace" },
  { id: "tasks", label: "Task board", subtitle: "Live task rows, six-clock timing, task details and output card", group: "workspace" },
  { id: "history", label: "History", subtitle: "Approved actions only; searchable, grouped, sanitized steps", group: "workspace" },
  { id: "settings", label: "Settings", subtitle: "Shell settings: safety, voice, shortcuts, point and service state", group: "setup" },
  { id: "onboarding", label: "Permissions & onboarding", subtitle: "7-step onboarding flow and macOS TCC / driver status", group: "setup" },
  { id: "point", label: "Point overlay", subtitle: "Point overlay controls, mark fade and sharing invariants", group: "setup" },
  { id: "about", label: "About & diagnostics", subtitle: "Version, backend wiring boundary, diagnostics refresh and gaps", group: "system" },
];

export const SCREEN_GROUPS: readonly { id: ScreenGroup; label: string }[] = [
  { id: "workspace", label: "Workspace" },
  { id: "setup", label: "Setup" },
  { id: "system", label: "System" },
];

export function screenDef(id: ScreenId): ScreenDef {
  return SCREENS.find((screen) => screen.id === id) ?? SCREENS[0];
}
