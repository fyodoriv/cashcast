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
    const dark = rules.find((r) => r instanceof CSSMediaRule && r.conditionText === "(prefers-color-scheme: dark)");
    for (const theme of [rules, Array.from(dark.cssRules)]) {
      const palette = theme.find((r) => r.selectorText === ":root").style;
      const ink = luminance(palette.getPropertyValue("--ink"));
      const background = luminance(palette.getPropertyValue("--surface-2"));
      expect((Math.max(ink, background) + 0.05) / (Math.min(ink, background) + 0.05)).toBeGreaterThanOrEqual(4.5);
    }
  } finally {
    style.remove();
  }
});
