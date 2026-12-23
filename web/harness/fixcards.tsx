import { createRoot } from "react-dom/client";
import "../src/styles.css";
import { cardData } from "../src/test/fixCardsFixture";
import type { FixRows } from "../src/types";
import { FixCategories, type FixCategoriesApi } from "../src/views/FixCategories";

// The decision cards with synthetic rows, for screenshots. No server, no user data.
const data: FixRows = JSON.parse(JSON.stringify(cardData).replaceAll(" CANARY", ""));
const api: FixCategoriesApi = {
  load: async () => data,
  categories: async () => ({ categories: [] }) as never,
  transfers: async () => ({ pairs: [] }),
  stage: async (_u, req) => ({ edits: req.edits.length, remembered: req.accepted.length }),
  run: async () => ({ action: "moneywiz", argv: [], exit: 0, output: "1 row will change" }),
};
const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <main>
      <FixCategories user="alex" api={api} />
    </main>,
  );
}
