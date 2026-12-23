import { createRoot } from "react-dom/client";
import "../src/styles.css";
import { Weekly } from "../src/views/Weekly";
import { realSizeReport } from "./data";

// A fixed synthetic report, for screenshots and the page-height measurement. No server, no user data.
const data = realSizeReport();
// ?items=1 gives the open data check three items in the new shape, to look at the item cards.
if (location.search.includes("items=1")) {
  const c = data.status?.checks.find((x) => x.id === "data-check-items");
  if (c)
    (c as { items?: unknown }).items = [
      { kind: "transfer-pair", title: "Test Chequing / Test Card", rows: 4, months: ["2026-11", "2026-12"], gap: "40.00", reasons: ["One side is missing.", "The dates are 6 days apart."], ask: "Which side is right?", link: "/#/fixcategories?pair=1", next: { text: "Decide it.", who: "you" } },
      { kind: "transfer-pair", title: "Test Savings / Test Chequing", rows: 2, months: ["2026-12"], gap: "900.00", reasons: ["The amounts differ by $900.00."], ask: "Which amount is right?", link: "/#/fixcategories?pair=2", next: { text: "Decide it.", who: "you" } },
      { kind: "duplicate-group", title: "Possible duplicate rows", rows: 3, months: ["2026-10"], gap: null, reasons: ["Same date and amount.", "Same payee.", "Seen in one file."], ask: "Are these the same row?", link: null, accounts: ["Test Card"], next: { text: "Look.", who: "you" } },
    ];
}
const api = { load: async () => data };
const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <main style={{ maxWidth: 1100, margin: "0 auto", padding: 16 }}>
      <Weekly user="alex" api={api} />
    </main>,
  );
}
