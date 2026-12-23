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
      { title: "Money moved between two of your accounts, but the two sides do not match", accounts: ["Test Chequing", "Test Card"], months: ["Nov 2026", "Dec 2026"], rows: 4, gap: "$40.00", reasons: ["One side is missing.", "The dates are 6 days apart."], question: "Which side is right?", href: "/#/fixcategories?pair=1" },
      { title: "Money moved between two of your accounts, but the amounts differ", accounts: ["Test Savings", "Test Chequing"], months: ["Dec 2026"], rows: 2, gap: "$900.00", reasons: ["The amounts differ by $900.00."], question: "Which amount is right?", href: "/#/fixcategories?pair=2" },
      { title: "A card payment with no matching deposit", accounts: ["Test Card"], months: ["Oct 2026"], rows: 1, gap: "$12.50", reasons: ["No deposit within 3 days.", "The bank shows the payment.", "MoneyWiz has no row."], question: "Add the deposit?", href: "/#/fixcategories?pair=3" },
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
