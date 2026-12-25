// English dictionary assembled from domain files (keeps each file within size limits).

import { enCore } from "./i18nEnCore";
import { enSettings } from "./i18nEnSettings";
import { enOnboarding } from "./i18nEnOnboarding";
import { enSurfaces } from "./i18nEnSurfaces";
import { enPanels } from "./i18nEnPanels";

export const en = { ...enCore, ...enSettings, ...enOnboarding, ...enSurfaces, ...enPanels };
export type MessageKey = keyof typeof en;
