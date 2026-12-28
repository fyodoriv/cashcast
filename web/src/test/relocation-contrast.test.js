import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

function luminance(color) {
  const [r, g, b] = color
    .slice(1)
    .match(/../g)
    .map((hex) => {
      const channel = Number.parseInt(hex, 16) / 255;
      return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
    });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

it("keeps the estimate date readable in both themes", () => {
  const style = document.createElement("style");
  style.textContent = readFileSync("src/styles.css", "utf8");
  document.head.append(style);
  try {
    const form = document.createElement("form");
    form.className = "action-form relocation-form";
    const field = form.appendChild(document.createElement("input"));
    field.type = "date";
    const rules = Array.from(style.sheet.cssRules);
    expect(
      rules.some(
        (rule) =>
          rule instanceof CSSStyleRule &&
          rule.style.color === "var(--ink)" &&
          rule.style.background === "var(--surface-2)" &&
          field.matches(rule.selectorText),
      ),
    ).toBe(true);
  } finally {
    style.remove();
  }
});

it.each(["index.html", "harness/fixcards.html", "harness/weekly.html"])(
  "%s advertises both schemes before the app starts",
  (path) => {
    const page = new DOMParser().parseFromString(readFileSync(path, "utf8"), "text/html");
    expect(page.querySelector('head meta[name="color-scheme"]')?.content).toBe("light dark");
  },
);

it("switches native controls and keeps text readable on paper and screen", () => {
  const style = document.createElement("style");
  style.textContent = readFileSync("src/palette.css", "utf8");
  document.head.append(style);
  try {
    const rules = Array.from(style.sheet.cssRules);
    const dark = rules.find((r) => r.conditionText === "screen and (prefers-color-scheme: dark)");
    expect(dark).toBeDefined();
    for (const [scheme, theme] of [
      ["light", rules],
      ["dark", Array.from(dark.cssRules)],
    ]) {
      const palette = theme.find((r) => r.selectorText === ":root").style;
      expect(palette.getPropertyValue("color-scheme")).toBe(scheme);
      const check = (text, background) => {
        const a = luminance(palette.getPropertyValue(`--${text}`));
        const b = luminance(palette.getPropertyValue(`--${background}`));
        expect(
          (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05),
          `${scheme} ${text} on ${background}`,
        ).toBeGreaterThanOrEqual(4.5);
      };
      for (const tone of ["ink", "muted", "accent", "neg", "pos", "invest", "warn", "faint"]) {
        for (const surface of ["bg", "surface", "surface-2", "accent-soft", "neg-soft", "invest-soft", "warn-soft"]) {
          check(tone, surface);
        }
      }
      check("accent-ink", "accent");
    }
  } finally {
    style.remove();
  }
});

it("uses the shared palette without fading completed decisions or disabled labels", () => {
  const style = document.createElement("style");
  style.textContent = readFileSync("src/styles.css", "utf8");
  expect(style.textContent).toContain('@import url("./palette.css")');
  document.head.append(style);
  const review = document.createElement("div");
  review.innerHTML =
    '<table><tbody><tr class="fix-done"><td>CANARY</td></tr></tbody></table><button class="fix-btn primary" disabled>CANARY</button>';
  document.body.append(review);
  try {
    expect(getComputedStyle(review.querySelector("button")).color).toBe("var(--muted)");
    for (const el of review.querySelectorAll("tr,button")) {
      expect(Number(getComputedStyle(el).opacity || 1)).toBe(1);
    }
  } finally {
    review.remove();
    style.remove();
  }
});
