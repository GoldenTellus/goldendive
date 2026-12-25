# Desktop shell i18n, light theme and accessibility baseline (H-04 / X-13)

Status: **baseline implemented in `apps/desktop`** (release-gate item still requires a real VoiceOver / Tauri screenshot audit before sign-off).

## i18n

- `apps/desktop/src/lib/i18n.ts`: `Locale = "en" | "zhHans" | "zhHant"`; typed `MessageKey` derived from the English dictionary; dictionaries `en`, `zhHans`, `zhHant`; `t(locale, key, params?)` with `{name}` interpolation; `resolveMessage()` falls back to English for missing/empty values, then to the key; `detectLocale()` maps `zh-TW` / `zh-HK` / `zh-MO` / `zh-Hant*` to `zhHant`, other `zh*` to `zhHans`, everything else to `en`; `getSystemLocale()` reads `navigator.language` (defaults to `en` when undefined); `resolveLocale()` uses an explicit preference or follows the system; `applyDocumentLocale()` updates `document.documentElement.lang` (`en` / `zh-Hans` / `zh-Hant`).
- Dictionaries are split for file-size limits: `i18nEn*.ts` (core, onboarding, surfaces, panels), `i18nZhHans*.ts` / `i18nZhHant*.ts` (overrides over English for deep technical notes). The completeness test (`src/lib/i18n.test.ts`) verifies every key exists in all three dictionaries, is non-empty and has identical placeholder sets.
- `apps/desktop/src/hooks/useI18n.tsx`: `I18nProvider`, `useI18n()` (locale + `t`), `translateFor(locale)`. Default context is English so components rendered standalone/SSR keep English copy; `App` wraps the shell and panel routes in `I18nProvider`.
- Persistence: `DesktopSettings.locale: Locale | null` (`null` = follow system) and `theme` are saved in `goldendive.settings.v1` in `localStorage`. Settings › General exposes English / 简体中文 / 繁體中文 and persists explicit choices. `main.tsx` also applies locale/theme before first render.

### Translated surfaces

Shell navigation/topbar/status pills/skip link, Home (StatusSummary, HUD, Confirmation, Esc matrix, Sharing/model visibility, Helper, Native panels), Settings (section titles/search, General, Safety & Privacy, Voice, Shortcuts, Point, Model & Service, Permissions, About, Helper, BYOK), Onboarding (screen chrome, 7 step titles, Welcome, Consent/recipient list, BYOK/local model, Permissions gate, Voice, Shortcuts/finish), Session / Run (form, modes/hints, task detail, approval card, live steps), Voice runtime (status/controls/transcripts/events), History (demo + live), Task board (demo + live), Output card (demo + live), Point overlay, secondary Panel windows, About/diagnostics chrome, Permission panel labels.

### Intentionally still English (documented deep strings)

- Backend/DTO values and protocol tokens: helper/relay/session/permission `detail`, `code`, `state`, task/step/event IDs, `ownerStep`/method text, `entry.limitations`, panel spec strings, command table notes (`COMMAND_NOTES` in `AboutScreen.tsx`), the remaining-gaps bullet list.
- Library-derived technical data: `VOICE_LIMITATIONS`, `VOICE_ERROR_HINTS`, `HELPER_TCC_NOTE`, `SESSION_LINE_EXAMPLES`, `PROVIDER_CONFIG_NOTE`, six-clock keys (`see/send/think/act/app/check`), demo/fixture task strings, clipboard/fallback diagnostics.
- Some long explanatory hints in `SettingsPanelsA.tsx` / `SettingsPanelsB.tsx` remain English; all primary labels, buttons, notices and validation text are translated.
- `formatTime()` uses the runtime locale via `toLocaleString([])`; system `languagechange` events are not watched yet (locale is resolved on render; a reload picks up a changed system language when `locale` is `null`).

## Light theme

- `apps/desktop/src/lib/theme.ts`: `ThemeMode = "system" | "dark" | "light"`; `resolveTheme()` uses `prefers-color-scheme` for `system` and defaults to dark when `matchMedia` is unavailable; `applyTheme()` sets `document.documentElement.dataset.theme` and `style.colorScheme`; `watchSystemTheme()` subscribes to system changes; `isThemeMode()` validates persisted values.
- `DesktopSettings.theme` defaults to `"system"` and persists in `localStorage`. Settings › General provides System / Dark / Light; `Shell` applies the resolved theme on mount and updates on appearance changes; `main.tsx` applies it before render.
- `apps/desktop/src/styles/theme.css` adds `color-scheme`, `[data-theme="light"]` `--gd-*` tokens and overrides for primary surfaces (body/shell, sidebar, cards, pills, notices, demo banners, field/list/table/input surfaces, preview cards, history/permission items, secondary panel windows, form controls). Contrast tokens: text `#141a24`, muted `#485364`, status colors `#b42318` / `#7a4200` / `#0b4f9e` / `#17663a` (all ≥4.5:1 on light backgrounds; asserted in `uiBaseline.test.tsx`).

## Accessibility baseline and gaps

Baseline implemented:

- Skip-to-content link in `App` (`href="#gd-main"`) and `<main id="gd-main" tabIndex={-1}>`; `.gd-skip-link` becomes visible on focus.
- Visible `:focus-visible` outline using `--gd-focus` (light fallback `#0b4f9e`) for links, buttons, inputs, selects, textareas and tabbable containers.
- `@media (prefers-reduced-motion: reduce)` disables transitions/animations and smooth scrolling.
- Language/theme selectors use Glisse `SegmentedControl` (`role="radiogroup"` with `role="radio"` buttons; keyboard/click handled by Glisse); controls carry `aria-label` in Settings/Voice and icon-only buttons on touched screens include text or `aria-label`; confirmation and approval cards use `role="group"` / live regions where present.
- Static/unit checks in `src/uiBaseline.test.tsx` and `src/lib/theme.test.ts`.

Remaining gaps (before claiming release-gate X-13 complete):

- Real macOS VoiceOver pass is still required: focus order through sidebar → main content, reading order of three-question fields, live announcements for `session://step`/`voice://event`, approval countdown announcements, language/theme switch announcement and focus restoration after dialogs/panels.
- Glisse built-in reduced-transparency / increased-contrast support is inherited but not verified on a real macOS desktop; 4.5:1 contrast should be re-measured over actual glass/backdrop pixels (not only solid token values).
- High-contrast / forced-colors mode and custom window zoom (70–160% HUD) are not covered by automated tests.
- `prefers-reduced-motion` disables CSS transitions; canvas/JS animations (future waveform/point fade) must honor the media query in code when wired.
- Remaining English deep strings above need product sign-off for zh-Hans / zh-Hant release polish; a few backend-generated status labels stay verbatim by design.
