import type { MessageKey } from "./i18nEn";
import { zhHansA } from "./i18nZhHansOverridesA";
import { zhHansB } from "./i18nZhHansOverridesB";
import { zhHansC } from "./i18nZhHansOverridesC";
import { zhHansD } from "./i18nZhHansOverridesD";

export const zhHansOverrides: Partial<Record<MessageKey, string>> = {
  ...zhHansA,
  ...zhHansB,
  ...zhHansC,
  ...zhHansD,
};
