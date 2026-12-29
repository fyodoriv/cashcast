import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { startWeekly } from "./api";
import "./styles.css";

const root = document.getElementById("root");
if (root) {
  const view = createRoot(root);
  const show = () =>
    view.render(
      <StrictMode>
        <App />
      </StrictMode>,
    );
  if (location.hash !== "#/weekly?open=orca") show();
  else {
    const failed = () =>
      view.render(<p role="alert">Could not open this session. Launch Weekly again from Cashcast.</p>);
    const timeout = window.setTimeout(failed, 30000);
    view.render(
      <main className="panel" aria-live="polite">
        <h2>Opening your weekly session…</h2>
        <input
          id="cashcast-weekly-launch"
          type="file"
          tabIndex={-1}
          aria-label="Connect to local Cashcast"
          style={{ position: "absolute", width: 1, height: 1, opacity: 0, pointerEvents: "none" }}
          onChange={async (event) => {
            const file = event.currentTarget.files?.[0];
            if (!file) return;
            window.clearTimeout(timeout);
            try {
              await startWeekly(file);
              show();
            } catch {
              failed();
            }
          }}
        />
      </main>,
    );
  }
}
