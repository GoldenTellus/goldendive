import type { MessageKey } from "./i18nEn";
import { zhHantA } from "./i18nZhHantOverridesA";
import { zhHantB } from "./i18nZhHantOverridesB";
import { zhHantC } from "./i18nZhHantOverridesC";
import { zhHantD } from "./i18nZhHantOverridesD";

export const zhHantOverrides: Partial<Record<MessageKey, string>> = {
  ...zhHantA,
  ...zhHantB,
  ...zhHantC,
  ...zhHantD,
};
