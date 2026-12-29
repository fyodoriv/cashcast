import { readFileSync } from "node:fs";
import { afterEach, expect, it } from "vitest";

afterEach(() => {
  document.head.innerHTML = "";
  document.body.innerHTML = "";
});

// The sidebar stacks the app menu vertically. The report's section menu must stay one row.
it("keeps the report menu in a row while the app menu stays a column", () => {
  const style = document.createElement("style");
  style.textContent = readFileSync("src/styles.css", "utf8");
  document.head.append(style);
  document.body.innerHTML =
    '<aside class="sidebar"><nav id="app"></nav></aside><nav id="report" class="report-nav"></nav>';
  const direction = (id) => getComputedStyle(document.getElementById(id)).flexDirection;
  expect(direction("app")).toBe("column");
  expect(direction("report")).toBe("row");
});
