import React from "react";
import ReactDOM from "react-dom/client";
import "glisse/styles.css";
import "./styles.css";
import { App } from "./App";
import { currentPanelRoute } from "./lib/panelWindows";

const panelRoute = currentPanelRoute();
if (panelRoute) {
  document.documentElement.dataset.panel = panelRoute;
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
