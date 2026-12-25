import React from "react";
import ReactDOM from "react-dom/client";
import "glisse/styles.css";
import "./styles.css";
import { App } from "./App";
import { currentPanelRoute } from "./lib/panelWindows";
import { getBrowserStorage } from "./lib/storage";
import { loadSettings } from "./lib/settings";
import { applyDocumentLocale, resolveLocale } from "./lib/i18n";
import { applyTheme, resolveTheme } from "./lib/theme";

const initialSettings = loadSettings(getBrowserStorage());
applyDocumentLocale(resolveLocale(initialSettings.locale));
applyTheme(resolveTheme(initialSettings.theme));

const panelRoute = currentPanelRoute();
if (panelRoute) {
  document.documentElement.dataset.panel = panelRoute;
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
