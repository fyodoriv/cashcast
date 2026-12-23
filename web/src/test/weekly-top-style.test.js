import { readFileSync } from "node:fs";
import { afterEach, expect, it } from "vitest";

afterEach(() => {
  document.head.innerHTML = "";
  document.body.innerHTML = "";
});

// A group line is one grid (mark, name, count, date or slot); its link sits at the right edge.
it("styles a group line as a grid with the link at the right edge", () => {
  const style = document.createElement("style");
  style.textContent = readFileSync("src/styles.css", "utf8");
  document.head.append(style);
  document.body.innerHTML =
    '<ul><li class="wt-group"><details class="wt-fold"><summary>x</summary></details><a class="wt-g-link">y</a></li></ul>';
  expect(getComputedStyle(document.querySelector(".wt-group summary")).display).toBe("grid");
  expect(getComputedStyle(document.querySelector(".wt-g-link")).position).toBe("absolute");
});
