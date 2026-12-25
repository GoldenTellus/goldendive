// Traditional Chinese dictionary (zh-Hant). Same fallback strategy as zhHans.

import type { MessageKey } from "./i18nEn";
import { en } from "./i18nEn";
import { zhHantOverrides } from "./i18nZhHantOverrides";

export const zhHant: Record<MessageKey, string> = { ...en, ...zhHantOverrides };
