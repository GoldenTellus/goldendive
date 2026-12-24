import React from "react";
import ReactDOM from "react-dom/client";
import { Button, Glass, SegmentedControl, Switch } from "glisse";

function App() {
  const [checked, setChecked] = React.useState(true);
  const [mode, setMode] = React.useState("overlay");
  return (
    <main style={{ minHeight: "100vh", padding: 24 }}>
      <Glass style={{ padding: 20, borderRadius: 24 }}>
        <h1>goldendive · Tauri 2 + Glisse PoC</h1>
        <p data-testid="summary">
          mode={mode} switch={String(checked)}
        </p>
        <SegmentedControl
          aria-label="Window kind"
          value={mode}
          onValueChange={setMode}
          items={[
            { value: "overlay", label: "Overlay" },
            { value: "hud", label: "HUD" },
            { value: "island", label: "Island" },
          ]}
        />
        <Switch aria-label="Demo switch" checked={checked} onCheckedChange={setChecked} />
        <Button variant="filled" onClick={() => setChecked(!checked)}>
          Toggle
        </Button>
      </Glass>
    </main>
  );
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
