// Simplified Chinese dictionary. Starts from English for deep technical notes that are
// intentionally left untranslated (documented in docs/audit/i18n-theme-a11y.md), then
// overrides every primary user-facing surface.

import type { MessageKey } from "./i18nEn";
import { en } from "./i18nEn";
import { zhHansOverrides } from "./i18nZhHansOverrides";

export const zhHans: Record<MessageKey, string> = { ...en, ...zhHansOverrides };
